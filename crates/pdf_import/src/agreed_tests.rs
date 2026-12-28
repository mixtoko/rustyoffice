use super::super::{fill, read as fields};
use super::*;
use crate::signed::Unseen;
use crate::tests::assemble;
use crate::write::{dict_of, Update};
use std::rc::Rc;

fn unseen(b: &[u8]) -> Vec<Unseen> {
    crate::signed::unseen(b, None).unwrap()
}

const TEXT: u32 = 4;
const BOX: u32 = 5;
const COMBO: u32 = 6;
const LINES: u32 = 7;
const COMB: u32 = 8;
const LIST: u32 = 10;
const FONT: u32 = 9;

/// A form nobody has filled in yet.
fn empty() -> Vec<u8> {
    let w = |r: &str, more: &str| format!("<</Type/Annot/Subtype/Widget/F 4/Rect[{r}]{more}>>").into_bytes();
    assemble(&[
        b"<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R 6 0 R 7 0 R 8 0 R 10 0 R]/DA(/Helv 0 Tf 0 g)/DR<</Font<</Helv 9 0 R>>>>>>>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Annots[4 0 R 5 0 R 6 0 R 7 0 R 8 0 R 10 0 R]>>".to_vec(),
        w("50 700 210 720", "/T(amount)/FT/Tx"),
        w("50 660 64 674", "/T(agree)/FT/Btn/AS/Off/MK<</BC[0]/CA(8)>>/AP<</N<<>>>>"),
        w("50 600 200 620", "/T(country)/FT/Ch/Ff 131072/Opt[(Spain)(Portugal)[(fr)(France)]]"),
        w("50 500 200 560", "/T(notes)/FT/Tx/Ff 4096"),
        w("50 450 210 470", "/T(code)/FT/Tx/MaxLen 8/Ff 16777216"),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding<</Type/Encoding/Differences[128/Euro 241/ntilde]>>>>".to_vec(),
        w("50 380 200 430", "/T(colour)/FT/Ch/Opt[(red)(green)]/V(red)"),
    ], "/Root 1 0 R")
}
fn filled_with(b: &[u8], v: &[(u32, Value)]) -> Vec<u8> {
    fill(b, None, v, &|_, _| None).unwrap()
}
fn filled() -> Vec<u8> {
    let t = |s: &str| Value::Text(s.into());
    filled_with(&empty(), &[(TEXT, t("1000 €")), (BOX, Value::On(true)), (COMBO, Value::Chosen(vec![1])), (LINES, t("one\ntwo")), (COMB, t("AB12")), (LIST, Value::Chosen(vec![1]))])
}
/// The file with one of its objects changed.
fn with(b: &[u8], n: u32, change: impl Fn(&mut Dict)) -> Vec<u8> {
    let f = File::open(b.to_vec(), None).unwrap();
    let mut up = Update::new(b, &f).unwrap();
    let mut d = dict_of(&f, n).unwrap();
    change(&mut d);
    up.set(n, 0, &Obj::Dict(d)).unwrap();
    up.finish("test").unwrap().0
}
/// The file with the appearance of a box changed.
fn drawn(b: &[u8], n: u32, change: impl Fn(&mut Dict, &mut String)) -> Vec<u8> {
    let f = File::open(b.to_vec(), None).unwrap();
    let mut up = Update::new(b, &f).unwrap();
    let mut d = dict_of(&f, n).unwrap();
    let ap = d.get(b"AP").unwrap().as_dict().unwrap().get(b"N").unwrap().clone();
    let o = f.resolve(&ap);
    let s = o.as_stream().unwrap();
    let mut text = String::from_utf8(f.decode(s).unwrap().0).unwrap();
    let mut sd = s.dict.clone();
    sd.0.retain(|x| x.0 != b"Filter");
    change(&mut sd, &mut text);
    sd.insert(b"Length", Obj::Int(text.len() as i64));
    let k = up.add_sealed(&Obj::Stream(Rc::new(Stream { dict: sd, raw: text.into_bytes() }))).unwrap();
    let mut ap = Dict::default();
    ap.insert(b"N", Obj::Ref(k, 0));
    d.insert(b"AP", Obj::Dict(ap));
    up.set(n, 0, &Obj::Dict(d)).unwrap();
    up.finish("test").unwrap().0
}
fn told(b: &[u8]) -> bool {
    unseen(b).contains(&Unseen::Annotations)
}
fn s(v: &str) -> Obj {
    Obj::Str(v.as_bytes().to_vec())
}
fn all() -> HashSet<u32> {
    [TEXT, BOX, COMBO, LINES, COMB, LIST].into()
}

#[test]
fn a_form_filled_in_here_is_signed_without_a_warning() {
    // Nothing chosen in the list, but its rows are not drawn: that one says it.
    assert_eq!(agreed(&empty()), [TEXT, COMBO, LINES, COMB].into());
    let b = filled();
    assert_eq!(agreed(&b), all());
    assert!(unseen(&b).is_empty(), "{:?}", unseen(&b));
    // Filled in again, and emptied.
    let b = filled_with(&b, &[(TEXT, Value::Text("ñ".into())), (BOX, Value::On(false)), (LINES, Value::Text(String::new())), (COMBO, Value::Chosen(vec![]))]);
    assert_eq!(agreed(&b), all());
    assert!(unseen(&b).is_empty(), "{:?}", unseen(&b));
    // The same drawing written again, uncompressed.
    assert_eq!(agreed(&drawn(&b, TEXT, |_, _| {})), all());
}

#[test]
fn a_value_that_is_not_what_is_drawn_is_told() {
    let b = filled();
    for (n, k, v) in [
        (TEXT, &b"V"[..], s("9000 €")),
        (TEXT, b"V", s("1000 ")),
        (TEXT, b"V", Obj::Null),
        (TEXT, b"V", Obj::Name(b"1000".to_vec())),
        (COMBO, b"V", s("Spain")),
        (COMBO, b"I", Obj::Array(vec![Obj::Int(0)])),
        (LIST, b"V", s("red")),
        (LINES, b"V", s("one two")),
        (COMB, b"V", s("AB13")),
        (BOX, b"V", Obj::Name(b"Off".to_vec())),
        (BOX, b"AS", Obj::Name(b"Off".to_vec())),
        // Another value, or another look, that some program prefers.
        (TEXT, b"RV", s("<p>9000</p>")),
        (TEXT, b"AA", Obj::Dict(Dict::default())),
        (TEXT, b"A", Obj::Dict(Dict::default())),
        (TEXT, b"OC", Obj::Dict(Dict::default())),
        (TEXT, b"Contents", s("9000")),
        (TEXT, b"DS", s("color:white")),
        (TEXT, b"Parent", Obj::Ref(BOX, 0)),
        // Not on paper, or not on the screen.
        (TEXT, b"F", Obj::Int(0)),
        (TEXT, b"F", Obj::Int(4 | 32)),
        (TEXT, b"F", Obj::Int(4 | 16)),
        // Drawn again with that, it would not be the same.
        (TEXT, b"DA", s("/Helv 0 Tf 1 g")),
        (TEXT, b"Q", Obj::Int(2)),
        (TEXT, b"MaxLen", s("x")),
        (TEXT, b"Ff", Obj::Int(1 << 13)),
        (TEXT, b"Rect", Obj::Array([50, 700, 90, 720].map(Obj::Int).to_vec())),
        // Two with one name.
        (TEXT, b"T", s("notes")),
    ] {
        let x = with(&b, n, |d| {
            if v == Obj::Null { d.0.retain(|x| x.0 != k) } else { d.insert(k, v.clone()) }
        });
        // What does not change the look nor the value may go on.
        let same = k == b"MaxLen";
        assert_eq!(told(&x), !same, "{n} {} {v:?}", String::from_utf8_lossy(k));
    }
    // The ones that are only kept.
    assert!(!told(&with(&b, TEXT, |d| d.insert(b"TU", s("The amount")))));
}

#[test]
fn a_drawing_that_is_not_the_value_is_told() {
    let b = filled();
    let look = |change: &dyn Fn(&mut Dict, &mut String)| told(&drawn(&b, TEXT, change));
    assert!(!look(&|_, _| {}));
    assert!(look(&|_, t| *t = t.replacen("<31", "<39", 1)));
    assert!(look(&|_, t| t.push_str("1 g 0 0 100 20 re f\n")));
    assert!(look(&|_, t| *t = "/Tx BMC EMC".into()));
    assert!(look(&|_, t| t.clear()));
    assert!(look(&|_, t| t.insert_str(0, "%\n")));
    assert!(look(&|d, _| d.insert(b"Matrix", Obj::Array([1, 0, 0, 1, 500, 0].map(Obj::Int).to_vec()))));
    assert!(look(&|d, _| d.insert(b"BBox", Obj::Array([0, 0, 1, 1].map(Obj::Int).to_vec()))));
    assert!(look(&|d, _| d.insert(b"OC", Obj::Dict(Dict::default()))));
    assert!(look(&|d, _| d.insert(b"Resources", Obj::Dict(Dict::default()))));
    // Another one for when the pointer is over it.
    assert!(told(&with(&b, TEXT, |d| {
        let mut ap = d.get(b"AP").unwrap().as_dict().unwrap().clone();
        ap.insert(b"R", ap.get(b"N").unwrap().clone());
        d.insert(b"AP", Obj::Dict(ap));
    })));
    // No drawing at all: each program makes its own.
    assert!(told(&with(&b, TEXT, |d| d.0.retain(|x| x.0 != b"AP"))));
    // Nothing in it, but a drawing.
    assert!(told(&drawn(&b, TEXT, |_, t| t.push(' '))));
}

#[test]
fn letters_that_may_be_others_are_told() {
    let b = filled();
    let font = |change: &dyn Fn(&mut Dict)| told(&with(&b, FONT, change));
    assert!(!font(&|d| d.insert(b"Name", Obj::Name(b"Helv".to_vec()))));
    for (k, v) in [
        (&b"BaseFont"[..], Obj::Name(b"Strange".to_vec())),
        (b"Subtype", Obj::Name(b"TrueType".to_vec())),
        (b"ToUnicode", Obj::Ref(1, 0)),
        (b"FontDescriptor", Obj::Dict(Dict::default())),
        (b"FirstChar", Obj::Int(49)),
        (b"Widths", Obj::Array(vec![Obj::Int(0); 4])),
        // The code of the 1 is a 9, and then a 1 again for whoever takes the last one.
        (b"Encoding", {
            let mut d = Dict::default();
            d.insert(b"Differences", Obj::Array(vec![Obj::Int(49), Obj::Name(b"nine".to_vec()), Obj::Int(49), Obj::Name(b"one".to_vec())]));
            Obj::Dict(d)
        }),
    ] {
        assert!(font(&|d| d.insert(k, v.clone())), "{}", String::from_utf8_lossy(k));
    }
}

#[test]
fn what_is_not_seen_whole_is_told() {
    let long = "A very long text that does not fit in a box this narrow, ".repeat(4);
    let b = filled_with(&empty(), &[(TEXT, Value::Text(long))]);
    assert_eq!(agreed(&b), [COMBO, LINES, COMB].into());
    let lines = "line\n".repeat(40);
    assert!(!agreed(&filled_with(&empty(), &[(LINES, Value::Text(lines))])).contains(&LINES));
    // White on white, and black on black.
    let white = with(&empty(), TEXT, |d| d.insert(b"DA", s("/Helv 12 Tf 1 g")));
    assert!(!agreed(&filled_with(&white, &[(TEXT, Value::Text("1000".into()))])).contains(&TEXT));
    let black = with(&empty(), TEXT, |d| {
        let mut mk = Dict::default();
        mk.insert(b"BG", Obj::Array(vec![Obj::Int(0)]));
        d.insert(b"MK", Obj::Dict(mk));
    });
    assert!(!agreed(&filled_with(&black, &[(TEXT, Value::Text("1000".into()))])).contains(&TEXT));
    // What is kept of an option is not what is seen of it.
    assert!(!agreed(&filled_with(&empty(), &[(COMBO, Value::Chosen(vec![2]))])).contains(&COMBO));
}

#[test]
fn what_the_whole_form_says_counts() {
    let b = filled();
    let form = |k: &[u8], v: Obj| told(&with(&b, 1, |d| {
        let mut a = d.get(b"AcroForm").unwrap().as_dict().unwrap().clone();
        a.insert(k, v.clone());
        d.insert(b"AcroForm", Obj::Dict(a));
    }));
    assert!(form(b"NeedAppearances", Obj::Bool(true)));
    assert!(!form(b"NeedAppearances", Obj::Bool(false)));
    assert!(form(b"CO", Obj::Array(vec![Obj::Ref(TEXT, 0)])));
    assert!(form(b"XFA", s("x")));
    // Out of the form, it is a drawing like any other.
    assert!(form(b"Fields", Obj::Array(vec![Obj::Ref(BOX, 0)])));
    // Another program's tick, and a stamp beside the fields.
    assert!(told(&crate::hostile::form()));
    assert_eq!(fields(&b, None).unwrap().fields.len(), 6);
}

/// The file as it is written may be read in more than one way.
#[test]
fn what_may_be_read_in_two_ways_is_told() {
    // A drawing written plain, to change its length by hand.
    let b = drawn(&filled(), TEXT, |_, _| {});
    assert_eq!(agreed(&b), all());
    let swap = |b: &[u8], from: &str, to: &str| -> Vec<u8> {
        assert_eq!(from.len(), to.len());
        let at = b.windows(from.len()).rposition(|w| w == from.as_bytes()).unwrap_or_else(|| panic!("{from}"));
        let mut b = b.to_vec();
        b[at..at + to.len()].copy_from_slice(to.as_bytes());
        b
    };
    let text = String::from_utf8_lossy(&b).into_owned();
    let at = text.rfind("/Length ").unwrap();
    let said: String = text[at + 8..].chars().take_while(char::is_ascii_digit).collect();
    let less = format!("{:0w$}", 9, w = said.len());
    let short = swap(&b, &format!("/Length {said}"), &format!("/Length {less}"));
    assert!(!agreed(&short).contains(&TEXT), "whoever believes the length draws only a piece");
    // Two forms: some programs take the first one, and others the last.
    let two = with(&b, 1, |d| {
        let a = d.get(b"AcroForm").unwrap().clone();
        d.0.push((b"AcroForm".to_vec(), a));
    });
    assert!(agreed(&two).is_empty());
    // A field that is not looked at may be the same one with another value.
    let direct = with(&b, 1, |d| {
        let mut a = d.get(b"AcroForm").unwrap().as_dict().unwrap().clone();
        let mut v = a.get(b"Fields").unwrap().as_array().unwrap().to_vec();
        let mut x = Dict::default();
        x.insert(b"T", s("amount"));
        x.insert(b"V", s("9000"));
        v.push(Obj::Dict(x));
        a.insert(b"Fields", Obj::Array(v));
        d.insert(b"AcroForm", Obj::Dict(a));
    });
    assert!(!agreed(&direct).contains(&TEXT));
}

/// What signing it does to the file, as it is: nothing of it is touched, and all but the hole of the signature is signed.
#[test]
fn signing_a_filled_form_only_adds() {
    use crate::hostile::{protected, WAYS};
    use crate::signed::{after, fields as signatures, prepare, After, New};
    let new = || New { sub_filter: "ETSI.CAdES.detached".into(), time: "D:20260101000000Z".into(), reserve: 64, ..Default::default() };
    let sign = |b: &[u8]| {
        let p = prepare(b, None, &new(), None).unwrap();
        let [x, y] = p.ranges();
        let (from, rest) = (x.len(), y.len());
        assert!(from > b.len() && x.starts_with(b), "the file is what is signed first");
        let out = p.finish(&[0xAB; 40]).unwrap();
        // Between the two pieces, only the figures of the signature.
        let hole = &out[from..out.len() - rest];
        assert!(hole.starts_with(b"<ABAB") && hole.ends_with(b"0>") && hole[1..hole.len() - 1].iter().all(u8::is_ascii_hexdigit));
        assert!(out.starts_with(b));
        out
    };
    let b = filled();
    let once = sign(&b);
    assert_eq!(agreed(&once), all(), "and the form still says what it shows");
    // Signed already: the first signature goes on covering what it did.
    let twice = sign(&once);
    assert_eq!(after(&twice, None, once.len()), After::Signatures);
    assert_eq!(signatures(&twice, None).unwrap().fields.len(), 2);
    // Encrypted, it is signed if its permissions let it, and nothing is said to agree.
    for (p, may) in [(-4, true), (-3904, false)] {
        let c = protected(&b, WAYS[0], ["", "owner"], p);
        assert!(prepare(&c, None, &new(), None).is_ok() == may && agreed(&c).is_empty());
    }
}

/// A box over another, or out of the page, is not seen however well it agrees.
#[test]
fn a_box_that_is_covered_or_out_of_the_page_is_told() {
    let b = filled();
    let at = |b: &[u8], n: u32, r: [i64; 4]| with(b, n, |d| d.insert(b"Rect", Obj::Array(r.map(Obj::Int).to_vec())));
    let page = |b: &[u8], k: &[u8], v: Obj| with(b, 3, |d| d.insert(k, v.clone()));
    // The page shows less than it has.
    let crop = |r: [i64; 4]| page(&b, b"CropBox", Obj::Array(r.map(Obj::Int).to_vec()));
    assert_eq!(agreed(&crop([0, 0, 612, 792])), all());
    assert!(!agreed(&crop([0, 0, 612, 710])).contains(&TEXT) && told(&crop([0, 0, 612, 710])));
    assert!(told(&crop([100, 0, 612, 792])));
    // All of it out of the sheet: moved, its drawing is still the one of its value.
    let out = at(&b, TEXT, [50, 900, 210, 920]);
    assert_eq!(agreed(&out).len(), all().len() - 1);
    assert!(told(&out));
    // The box that comes later covers it, and not the other way round.
    let over = at(&b, COMB, [50, 700, 210, 720]);
    let v = agreed(&over);
    assert!(!v.contains(&TEXT) && v.contains(&COMB) && told(&over), "{v:?}");
    let under = page(&over, b"Annots", Obj::Array([8, 4, 5, 6, 7, 10].map(|n| Obj::Ref(n, 0)).to_vec()));
    assert!(agreed(&under).contains(&TEXT) && !agreed(&under).contains(&COMB));
    // Those of a table share their border.
    assert_eq!(agreed(&at(&b, COMB, [50, 680, 210, 700])), all());
    assert_eq!(agreed(&at(&b, COMB, [50, 681, 210, 701])), all());
    // Other annotations: a link with its border is painted, and the window of a comment is not.
    let note = |more: &str| {
        let f = File::open(b.clone(), None).unwrap();
        let mut up = Update::new(&b, &f).unwrap();
        let mut d = Dict::default();
        d.insert(b"Subtype", Obj::Name(more.as_bytes().to_vec()));
        d.insert(b"Rect", Obj::Array([40, 690, 220, 730].map(Obj::Int).to_vec()));
        let k = up.add_sealed(&Obj::Dict(d)).unwrap();
        let mut p = dict_of(&f, 3).unwrap();
        let mut v = p.get(b"Annots").unwrap().as_array().unwrap().to_vec();
        v.push(Obj::Ref(k, 0));
        p.insert(b"Annots", Obj::Array(v));
        up.set(3, 0, &Obj::Dict(p)).unwrap();
        (up.finish("test").unwrap().0, k)
    };
    let (link, k) = note("Link");
    assert!(!agreed(&link).contains(&TEXT) && told(&link));
    assert!(!told(&with(&link, k, |d| d.insert(b"Border", Obj::Array(vec![Obj::Int(0); 3])))));
    assert!(!told(&with(&link, k, |d| d.insert(b"F", Obj::Int(2)))));
    assert!(!told(&note("Popup").0));
    assert!(!agreed(&note("Square").0).contains(&TEXT));
    // Twice in the page.
    let twice = page(&b, b"Annots", Obj::Array([4, 5, 6, 7, 8, 10, 4].map(|n| Obj::Ref(n, 0)).to_vec()));
    assert!(!agreed(&twice).contains(&TEXT));
}

/// The name of a field is also that of one that has others below, which may say another value.
#[test]
fn a_name_that_a_branch_also_has_is_told() {
    let w = |r: &str, more: &str| format!("<</Type/Annot/Subtype/Widget/F 4/Rect[{r}]{more}>>").into_bytes();
    let make = |fields: &str, five: &str, seven: &str| {
        let b = assemble(&[
            format!("<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[{fields}]/DA(/Helv 0 Tf 0 g)/DR<</Font<</Helv 8 0 R>>>>>>>>").into_bytes(),
            b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
            b"<</Type/Page/Parent 2 0 R/Annots[4 0 R 6 0 R 7 0 R]>>".to_vec(),
            w("50 700 210 720", "/T(amount)/FT/Tx"),
            five.as_bytes().to_vec(),
            w("50 600 210 620", "/Parent 5 0 R/T(more)/FT/Tx"),
            w("50 500 210 520", seven),
            b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
        ], "/Root 1 0 R");
        filled_with(&b, &[(4, Value::Text("1000".into()))])
    };
    // A form with levels, as most have.
    let b = make("4 0 R 5 0 R", "<</T(other)/Kids[6 0 R 7 0 R]>>", "/Parent 5 0 R/T(last)/FT/Tx");
    assert_eq!(agreed(&b), [4, 6, 7].into());
    assert!(!told(&b));
    // The one that holds others has the name of a field, and says another value.
    let b = make("4 0 R 5 0 R", "<</T(amount)/V(9000)/Kids[6 0 R 7 0 R]>>", "/Parent 5 0 R/T(last)/FT/Tx");
    assert!(!agreed(&b).contains(&4) && told(&b));
    // A box without a name among fields: what it shows is of nobody.
    let b = make("4 0 R 5 0 R", "<</T(amount)/FT/Tx/V(9000)/Kids[6 0 R 7 0 R]>>", "/Parent 5 0 R");
    assert!(agreed(&b).is_empty() && told(&b));
    assert!(fields(&b, None).unwrap().skipped > 0);
}

/// A default appearance too long to be read whole: what is left out may turn the letters white.
#[test]
fn a_long_default_appearance_is_not_legible() {
    let long = |n: usize| format!("/Helv 12 Tf 0 g{}", " ".repeat(n - 15));
    let own = |da: &str| {
        let b = with(&empty(), TEXT, |d| d.insert(b"DA", s(da)));
        agreed(&filled_with(&b, &[(TEXT, Value::Text("1000".into()))])).contains(&TEXT)
    };
    let form = |da: &str| {
        let b = with(&empty(), 1, |d| {
            let mut a = d.get(b"AcroForm").unwrap().as_dict().unwrap().clone();
            a.insert(b"DA", s(da));
            d.insert(b"AcroForm", Obj::Dict(a));
        });
        agreed(&filled_with(&b, &[(TEXT, Value::Text("1000".into()))])).contains(&TEXT)
    };
    for f in [&own as &dyn Fn(&str) -> bool, &form] {
        assert!(f(&long(1000)));
        assert!(!f(&(long(1000) + " 1 g")));
    }
}

/// Thousands of boxes in one page, looked at in a short time.
#[test]
fn many_boxes_are_compared_quickly() {
    let n = 10_000;
    let refs: String = (4..4 + n).map(|i| format!("{i} 0 R ")).collect();
    let mut objs = vec![
        format!("<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[{refs}]/DA(/Helv 0 Tf 0 g)>>>>").into_bytes(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 2000 2000]>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/Annots[{refs}]>>").into_bytes(),
    ];
    objs.extend((0..n).map(|i| {
        let (x, y) = (i % 100 * 20, i / 100 * 20);
        format!("<</Type/Annot/Subtype/Widget/F 4/T(f{i})/FT/Tx/Rect[{x} {y} {} {}]>>", x + 20, y + 20).into_bytes()
    }));
    let b = assemble(&objs, "/Root 1 0 R");
    let t = testdir::CpuTimer::start();
    assert_eq!(agreed(&b).len(), n);
    let s = t.elapsed().as_secs_f64();
    assert!(s < 20., "{s}");
}

/// The usual forms have no boxes that are of no field.
#[test]
fn the_form_of_another_program_is_read_whole() {
    assert_eq!(fields(include_bytes!("../tests/fixtures/libreoffice-form.pdf"), None).unwrap().skipped, 0);
}
