//! Small files built to exhaust the reader: each one asked for gigabytes, minutes or a panic
//! before its limit was added. The tests check that they no longer do, and the fuzzer starts
//! from them.
use crate::odg::NS;
use crate::object::{Dict, Obj, Stream};
use encryption::pdf_read::{Decryptor, Handler, Method};
use std::io::Write;

fn zlib(b: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
    // Writing to memory does not fail.
    let _ = e.write_all(b);
    e.finish().unwrap_or_default()
}
fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut v = format!("<<{dict}/Length {}>>\nstream\n", data.len()).into_bytes();
    v.extend_from_slice(data);
    v.extend_from_slice(b"\nendstream");
    v
}
/// A PDF from its objects (numbered from 1), with a cross-reference table.
pub fn assemble(objects: &[Vec<u8>], trailer: &str) -> Vec<u8> {
    let mut b = b"%PDF-1.7\n".to_vec();
    let mut offs = vec![];
    for (i, o) in objects.iter().enumerate() {
        offs.push(b.len());
        b.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        b.extend_from_slice(o);
        b.extend_from_slice(b"\nendobj\n");
    }
    let x = b.len();
    b.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offs {
        b.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    b.extend_from_slice(format!("trailer\n<</Size {}/Root 1 0 R{trailer}>>\nstartxref\n{x}\n%%EOF\n", objects.len() + 1).as_bytes());
    b
}
/// One page with `content`, its resources (written as a dictionary) and more objects from 5 on.
fn page(media: &str, resources: &str, content: &[u8], more: Vec<Vec<u8>>) -> Vec<u8> {
    let mut o = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        format!("<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[{media}]>>").into_bytes(),
        format!("<</Type/Page/Parent 2 0 R/Resources<<{resources}>>/Contents 4 0 R>>").into_bytes(),
        stream("/Filter/FlateDecode", &zlib(content)),
    ];
    o.extend(more);
    assemble(&o, "")
}

/// A CID font whose `/W` covers from -1 to the largest integer.
pub fn cid_widths() -> Vec<u8> {
    page("0 0 612 792", "/Font<</F 5 0 R>>", b"BT /F 12 Tf 72 700 Td <00010002> Tj ET", vec![
        b"<</Type/Font/Subtype/Type0/BaseFont/X/Encoding/Identity-H/DescendantFonts[6 0 R]>>".to_vec(),
        b"<</Type/Font/Subtype/CIDFontType2/BaseFont/X/W[-1 9223372036854775807 500 0[1 2 3]]>>".to_vec(),
    ])
}

/// A `ToUnicode` that gives thirty thousand characters to one code and to a range of all of them.
pub fn long_to_unicode() -> Vec<u8> {
    let long = "0041".repeat(30_000);
    let cmap = format!("1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <0001> <{long}> endbfchar 1 beginbfrange <0000> <FFFF> <{long}> endbfrange");
    page("0 0 612 792", "/Font<</F 5 0 R>>", b"BT /F 12 Tf 72 700 Td <0001000100010001> Tj ET", vec![
        format!("<</Type/Font/Subtype/Type0/BaseFont/X/Encoding/Identity-H/DescendantFonts[<</Subtype/CIDFontType2>>]/ToUnicode 6 0 R>>").into_bytes(),
        stream("/Filter/FlateDecode", &zlib(cmap.as_bytes())),
    ])
}

/// Thousands of streams without `endstream`, in a file whose cross-reference is lost.
pub fn streams_without_end(n: usize) -> Vec<u8> {
    let mut b = b"%PDF-1.7\n1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj\n3 0 obj <</Type/Page/Parent 2 0 R/Contents 4 0 R>> endobj\n".to_vec();
    for k in 0..n {
        b.extend_from_slice(format!("{} 0 obj <</Length 99999999>> stream\n0 0 1 1 re f\n", k + 4).as_bytes());
    }
    b.extend_from_slice(b"trailer <</Root 1 0 R>>\n%%EOF\n");
    b
}

/// A content that grows to `mb` megabytes, packed twice: a few kilobytes.
pub fn packed_twice(mb: usize) -> Vec<u8> {
    let data = zlib(&zlib(&b"0 0 1 1 re f\n".repeat((mb << 20) / 13)));
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Contents 4 0 R>>".to_vec(),
        stream("/Filter[/FlateDecode/FlateDecode]", &data),
    ];
    assemble(&objects, "")
}

/// A page whose content is the same stream, of `kb` kilobytes, `n` times.
pub fn same_content(n: usize, kb: usize) -> Vec<u8> {
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/Contents[{}]>>", "4 0 R ".repeat(n)).into_bytes(),
        stream("/Filter/FlateDecode", &zlib(&vec![b' '; kb << 10])),
    ];
    assemble(&objects, "")
}

/// Object streams of 16 MB each once decompressed, found by rebuilding the cross-reference.
pub fn object_streams(n: usize) -> Vec<u8> {
    let mut o = vec![b"<</Type/Catalog/Pages 2 0 R>>".to_vec(), b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(), b"<</Type/Page/Parent 2 0 R>>".to_vec()];
    for k in 0..n {
        let mut data = format!("{} 0 ", 1000 + k).into_bytes();
        data.resize(16 << 20, b' ');
        data.extend_from_slice(b"<<>>");
        o.push(stream("/Type/ObjStm/N 1/First 0/Filter/FlateDecode", &zlib(&data)));
    }
    // Without a cross-reference: the reader has to look at every object.
    let mut b = assemble(&o, "");
    let x = b.windows(5).rposition(|w| w == b"xref\n").unwrap_or(0);
    b.truncate(x);
    b.extend_from_slice(b"trailer <</Root 1 0 R>>\n%%EOF\n");
    b
}

/// `pages` pages that share a content of `shapes` rectangles.
pub fn many_pages(pages: usize, shapes: usize) -> Vec<u8> {
    let kids: String = (0..pages).map(|k| format!("{} 0 R ", 5 + k)).collect();
    let content = "0 0 1 1 re f\n".repeat(shapes);
    let mut o = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        format!("<</Type/Pages/Kids[{kids}]/Count {pages}/MediaBox[0 0 612 792]>>").into_bytes(),
        b"<<>>".to_vec(),
        stream("/Filter/FlateDecode", &zlib(content.as_bytes())),
    ];
    for _ in 0..pages {
        o.push(b"<</Type/Page/Parent 2 0 R/Contents 4 0 R>>".to_vec());
    }
    assemble(&o, "")
}

/// A form of `spaces` blank bytes, drawn three times by each of ten nested forms.
pub fn nested_forms(spaces: usize) -> Vec<u8> {
    let levels = 10;
    let mut more = vec![];
    for k in 0..levels {
        // Form k is object 5 + k and draws form k + 1 three times.
        let next = 5 + k + 1;
        more.push(stream(&format!("/Type/XObject/Subtype/Form/BBox[0 0 612 792]/Resources<</XObject<</X {next} 0 R>>>>/Filter/FlateDecode"), &zlib(b"/X Do /X Do /X Do")));
    }
    more.push(stream("/Type/XObject/Subtype/Form/BBox[0 0 612 792]/Filter/FlateDecode", &zlib(&vec![b' '; spaces])));
    page("0 0 612 792", "/XObject<</X 5 0 R>>", b"/X Do", more)
}

/// A dictionary of `n` keys.
pub fn many_keys(n: usize) -> Vec<u8> {
    let mut d = String::from("<</Type/Page/Parent 2 0 R");
    for k in 0..n {
        d.push_str(&format!("/K{k} {k}"));
    }
    d.push_str(">>");
    assemble(&[b"<</Type/Catalog/Pages 2 0 R>>".to_vec(), b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(), d.into_bytes()], "")
}

/// An image of 8192×8192 in 32 colourants with one row of data.
pub fn huge_image() -> Vec<u8> {
    let names: String = (0..32).map(|k| format!("/C{k}")).collect();
    let row = vec![0x55u8; 8192 * 32 / 8];
    page("0 0 612 792", "/XObject<</I 5 0 R>>", b"q 500 0 0 500 50 50 cm /I Do Q", vec![stream(
        &format!("/Type/XObject/Subtype/Image/Width 8192/Height 8192/BitsPerComponent 1/ColorSpace[/DeviceN[{names}]/DeviceRGB<</FunctionType 2/Domain[0 1]/C0[0 0 0]/C1[1 1 1]/N 1>>]/Filter/FlateDecode"),
        &zlib(&row),
    )])
}

/// Numbers at the end of the integers where the reader adds to them.
pub fn huge_numbers() -> Vec<u8> {
    let mut b = page("0 0 612 792", "/Font<</F 5 0 R>>", b"BT /F 12 Tf 72 700 Td (ab) Tj ET", vec![
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 9223372036854775807/Widths[1 2 3]/Encoding<</Differences[9223372036854775807/a/b/c]>>>>".to_vec(),
    ]);
    // A section of the cross-reference that starts at the largest number.
    let at = b.len();
    b.extend_from_slice(format!("xref\n9223372036854775807 2\n0000000000 65535 f \n0000000009 00000 n \ntrailer <</Size 3/Root 1 0 R/Prev {}>>\nstartxref\n{at}\n%%EOF\n", b.windows(5).rposition(|w| w == b"xref\n").unwrap_or(0)).as_bytes());
    // And a cross-reference stream whose `/Index` starts there too.
    let rows = [1u8, 0, 9, 0];
    let x = b.len();
    b.extend_from_slice(format!("99 0 obj <</Type/XRef/Size 3/W[1 2 1]/Index[9223372036854775807 1 0 1]/Root 1 0 R/Prev {at}/Length {}>> stream\n", rows.len()).as_bytes());
    b.extend_from_slice(&rows);
    b.extend_from_slice(format!("\nendstream endobj\nstartxref\n{x}\n%%EOF\n").as_bytes());
    b
}

/// Matrices that reach infinity, around text and a picture.
pub fn infinite_matrices() -> Vec<u8> {
    page("0 0 612 792", "/Font<</F 5 0 R>>", b"q 1e300 1e300 1e300 1e300 0 0 cm 1e300 0 0 1e300 0 0 cm BT /F 12 Tf (x) Tj ET BI /W 1 /H 1 /BPC 8 /CS /G ID \x80 EI Q", vec![b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec()])
}

/// `n` lines of one short word, each below the other, which make a single paragraph.
pub fn many_lines(n: usize) -> Vec<u8> {
    let mut c = String::from("BT /F 0.2 Tf 10 59990 Td 0.24 TL ");
    for _ in 0..n {
        c.push_str("(a) ' ");
    }
    c.push_str("ET");
    page("0 0 1000 60000", "/Font<</F 5 0 R>>", c.as_bytes(), vec![b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec()])
}

/// Two pages with an inline image each, of different colours.
pub fn two_inline_images() -> Vec<u8> {
    let o = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R 5 0 R]/Count 2/MediaBox[0 0 612 792]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Contents 4 0 R>>".to_vec(),
        stream("", b"q 100 0 0 100 50 50 cm BI /W 1 /H 1 /BPC 8 /CS /RGB ID \xff\x00\x00 EI Q"),
        b"<</Type/Page/Parent 2 0 R/Contents 6 0 R>>".to_vec(),
        stream("", b"q 100 0 0 100 50 50 cm BI /W 1 /H 1 /BPC 8 /CS /RGB ID \x00\x00\xff EI Q"),
    ];
    assemble(&o, "")
}

/// A form that decompresses to more than is allowed, drawn `draws` times.
pub fn failing_form(mb: usize, draws: usize) -> Vec<u8> {
    page("0 0 612 792", "/XObject<</X 5 0 R>>", "/X Do\n".repeat(draws).as_bytes(), vec![stream("/Type/XObject/Subtype/Form/BBox[0 0 1 1]/Filter/FlateDecode", &zlib(&vec![b' '; mb << 20]))])
}

/// An indexed colour space whose table decompresses to more than is allowed, set `uses` times.
pub fn failing_palette(mb: usize, uses: usize) -> Vec<u8> {
    page("0 0 612 792", "/ColorSpace<</C [/Indexed/DeviceRGB 255 5 0 R]>>", "/C cs 1 sc\n".repeat(uses).as_bytes(), vec![stream("/Filter/FlateDecode", &zlib(&vec![0u8; mb << 20]))])
}

/// A font written in the resources (not as an object) with `widths` widths, set `uses` times.
pub fn direct_font(widths: usize, uses: usize) -> Vec<u8> {
    let w = "1 ".repeat(widths);
    let font = format!("<</Type/Font/Subtype/Type0/BaseFont/X/Encoding/Identity-H/DescendantFonts[<</Subtype/CIDFontType2/W[0[{w}]]>>]>>");
    page("0 0 612 792", &format!("/Font<</B {font}>>"), "BT /B 1 Tf ET\n".repeat(uses).as_bytes(), vec![])
}

/// `forms` forms, drawn in turn `draws` times in all.
pub fn many_forms(forms: usize, draws: usize) -> Vec<u8> {
    let names: String = (0..forms).map(|k| format!("/X{k} {} 0 R", 5 + k)).collect();
    let content: String = (0..draws).map(|k| format!("/X{} Do\n", k % forms)).collect();
    let more = (0..forms).map(|k| stream("/Type/XObject/Subtype/Form/BBox[0 0 1 1]", format!("{k} 0 0 rg").as_bytes())).collect();
    page("0 0 612 792", &format!("/XObject<<{names}>>"), content.as_bytes(), more)
}

/// A file without cross-reference and `trailers` trailers of `keys` keys each, in descending
/// order (the worst for a dictionary kept sorted).
pub fn many_trailers(trailers: usize, keys: usize) -> Vec<u8> {
    let mut b = b"%PDF-1.7\n1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj\n3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]>> endobj\n".to_vec();
    for t in 0..trailers {
        b.extend_from_slice(b"trailer <<");
        for k in (0..keys).rev() {
            b.extend_from_slice(format!("/K{t}x{k:08} 0").as_bytes());
        }
        b.extend_from_slice(b"/Root 1 0 R>>\n");
    }
    b.extend_from_slice(b"%%EOF\n");
    b
}

/// `images` different Separation images of `side`×`side` at one bit, through a sampled
/// function, with data just above what is let through (1 % of what they take).
pub fn tint_images(images: usize, side: usize) -> Vec<u8> {
    let row = side.div_ceil(8);
    let names: String = (0..images).map(|k| format!("/I{k} {} 0 R", 6 + k)).collect();
    let content: String = (0..images).map(|k| format!("q 600 0 0 600 0 0 cm /I{k} Do Q\n")).collect();
    let mut more = vec![stream("/FunctionType 0/Domain[0 1]/Range[0 1 0 1 0 1]/Size[2]/BitsPerSample 8", &[0, 0, 0, 255, 128, 0])];
    for k in 0..images {
        let mut data = vec![0u8; row * side / 100 + row + 1];
        data.iter_mut().enumerate().for_each(|(i, x)| *x = (i * 31 + k) as u8);
        more.push(stream(&format!("/Type/XObject/Subtype/Image/Width {side}/Height {side}/BitsPerComponent 1/ColorSpace[/Separation/Spot/DeviceRGB 5 0 R]/Filter/FlateDecode"), &zlib(&data)));
    }
    page("0 0 612 792", &format!("/XObject<<{names}>>"), content.as_bytes(), more)
}

/// A page that writes `content` with a Type 3 font: `a` is drawn by `letter`, `b` too but its name
/// says nothing, and `c` has no drawing.
pub fn drawn_font(letter: &[u8], content: &[u8]) -> Vec<u8> {
    page("0 0 612 792", "/Font<</F 5 0 R>>", content, vec![
        b"<</Type/Font/Subtype/Type3/FontBBox[0 0 10 10]/FontMatrix[0.1 0 0 0.1 0 0]/FirstChar 97/LastChar 99/Widths[10 10 10]/Encoding<</Differences[97/a/g2/g3]>>/CharProcs<</a 6 0 R/g2 6 0 R>>/Resources<</Font<</F 5 0 R>>>>>>".to_vec(),
        stream("/Filter/FlateDecode", &zlib(letter)),
    ])
}

/// A font of squares, each as big as its number says: `a`, `b`... and the last one for nothing.
pub fn squares(glyphs: u16) -> Vec<u8> {
    let p = |x, y| fontfile::Point { x, y, on: true };
    let mut f = fontfile::NewFont { family: "Squares".into(), units: 1000, ascent: 0.9, descent: 0.2, ..Default::default() };
    for g in 0..glyphs {
        let side = 200. + g as f32;
        f.glyphs.push((fontfile::Outline { contours: vec![vec![p(0., 0.), p(0., side), p(side, side), p(side, 0.)]] }, 0.5 + g as f32 / 1000.));
        if g > 0 && g + 1 < glyphs {
            f.chars.insert(96 + g as u32, g);
        }
    }
    f.build().unwrap_or_default()
}

/// A page with an embedded font used with one byte and with two per letter; `font` is the
/// program and `key` where it goes (`FontFile`, `FontFile2` or `FontFile3` with its kind).
pub fn embedded_font(font: &[u8], key: &str, kind: &str, content: &[u8]) -> Vec<u8> {
    let cmap = b"1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfchar <0001> <0041> <0002> <00660069> endbfchar";
    let widths = "600 ".repeat(30);
    page("0 0 612 792", "/Font<</F 5 0 R/G 8 0 R>>", content, vec![
        format!("<</Type/Font/Subtype/TrueType/BaseFont/ABCDEF+Squares/FirstChar 97/Widths[{widths}]/Encoding/WinAnsiEncoding/FontDescriptor 6 0 R>>").into_bytes(),
        format!("<</Type/FontDescriptor/FontName/ABCDEF+Squares/Flags 32/{key} 7 0 R>>").into_bytes(),
        // Not compressed, so that the fuzzer changes the font itself.
        stream(kind, font),
        b"<</Type/Font/Subtype/Type0/BaseFont/GHIJKL+Squares/Encoding/Identity-H/DescendantFonts[9 0 R]/ToUnicode 10 0 R>>".to_vec(),
        b"<</Type/Font/Subtype/CIDFontType2/BaseFont/GHIJKL+Squares/CIDToGIDMap/Identity/DW 600/FontDescriptor 6 0 R>>".to_vec(),
        stream("", cmap),
    ])
}

/// Many fonts, each with every one of its letters used.
pub fn many_fonts(fonts: usize) -> Vec<u8> {
    let file = squares(200);
    let names: String = (0..fonts).map(|k| format!("/F{k} {} 0 R", 6 + 2 * k)).collect();
    let letters: String = (97..122u8).map(|c| c as char).collect();
    let content: String = (0..fonts).map(|k| format!("BT /F{k} 9 Tf 20 {} Td ({letters}) Tj ET\n", k % 700)).collect();
    let mut more = vec![stream("/Filter/FlateDecode", &zlib(&file))];
    for k in 0..fonts {
        more.push(format!("<</Type/Font/Subtype/TrueType/BaseFont/AAAAAA+S{k}/FirstChar 97/Encoding/WinAnsiEncoding/FontDescriptor {} 0 R>>", 7 + 2 * k).into_bytes());
        more.push(format!("<</Type/FontDescriptor/FontName/AAAAAA+S{k}/Flags 32/FontFile2 5 0 R>>").into_bytes());
    }
    page("0 0 612 792", &format!("/Font<<{names}>>"), content.as_bytes(), more)
}

/// `n` clipping paths with many crossings, one inside another, and shapes through them.
pub fn clips(n: usize, points: usize) -> Vec<u8> {
    let mut c = String::new();
    for k in 0..n {
        for i in 0..points {
            // A star that jumps across: every line crosses most of the others.
            let a = (i * (points / 2)) as f64 / points as f64 * std::f64::consts::TAU + k as f64;
            c.push_str(&format!("{:.2} {:.2} {} ", 300. + 250. * a.cos(), 400. + 250. * a.sin(), if i == 0 { "m" } else { "l" }));
        }
        c.push_str(if k % 2 == 0 { "h W* n\n" } else { "h W n\n" });
        c.push_str("q 0.5 g 100 100 400 500 re f 5 w 0 0 m 600 700 l S Q\n");
        if k % 8 == 7 {
            c.push_str("Q q\n");
        }
    }
    page("0 0 612 792", "", format!("q {c}").as_bytes(), vec![])
}

/// A pattern whose cell is filled with itself and with gradients, and gradients of odd numbers.
pub fn patterns() -> Vec<u8> {
    let f = "/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>";
    page(
        "0 0 612 792",
        "/Pattern<</P 5 0 R/Q 6 0 R/R 7 0 R>>/Shading<</S 8 0 R/T 9 0 R>>",
        b"/Pattern cs /P scn 0 0 612 792 re f /Q scn 50 50 200 200 re f /R scn 300 50 200 200 re B q 100 300 200 200 re W n /S sh Q q 1 0.5 -0.5 1 200 200 cm 100 300 m 200 500 l 300 300 l h W n /T sh Q",
        vec![
            stream("/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 40 40]/XStep 40/YStep 40/Resources<</Pattern<</P 5 0 R/Q 6 0 R>>>>", b"/Pattern cs /P scn 0 0 40 40 re f /Q scn 5 5 m 20 30 l 30 5 l f"),
            format!("<</PatternType 2/Matrix[1 0 0 1 50 50]/Shading<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 100 100]{f}>>>>").into_bytes(),
            format!("<</PatternType 2/Matrix[1e-9 0 0 1e9 0 0]/Shading<</ShadingType 3/ColorSpace/DeviceRGB/Coords[0 0 1e30 0 0 -5]/Extend[true false]{f}>>>>").into_bytes(),
            format!("<</ShadingType 3/ColorSpace/DeviceRGB/Coords[200 400 0 200 400 80]/Extend[false false]{f}>>").into_bytes(),
            format!("<</ShadingType 2/ColorSpace/DeviceRGB/Coords[100 300 100 300]/Extend[true true]{f}>>").into_bytes(),
        ],
    )
}

/// A pattern filled with itself, and nothing else.
pub fn pattern_in_itself() -> Vec<u8> {
    let cell = stream("/PatternType 1/PaintType 1/BBox[0 0 40 40]/XStep 40/YStep 40/Resources<</Pattern<</P 5 0 R>>>>", b"/Pattern cs /P scn 0 0 40 40 re f 5 5 m 20 30 l 30 5 l f");
    page("0 0 612 792", "/Pattern<</P 5 0 R>>", b"/Pattern cs /P scn 0 0 612 792 re f", vec![cell])
}

/// Scans: fax in its three kinds and JBIG2, with data that means little or a lot of work.
pub fn scans(images: usize, side: usize) -> Vec<u8> {
    let names: String = (0..images).map(|k| format!("/I{k} {} 0 R", 6 + k)).collect();
    let content: String = (0..images).map(|k| format!("q 600 0 0 600 0 0 cm /I{k} Do Q\n")).collect();
    // The page and a generic region drawn over it again and again.
    let be = |v: u32| v.to_be_bytes();
    let region = |n: u32, w: u32, h: u32| {
        let data = [0x55u8, 0xAA, 0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xFF, 0xAC];
        let mut b = [&be(n)[..], &[38, 0, 1], &be(18 + 8 + data.len() as u32)].concat();
        b.extend([&be(w)[..], &be(h), &be(0), &be(0), &[2, 0, 3, 255, 253, 255, 2, 254, 254, 254]].concat());
        b.extend(data);
        b
    };
    let mut jbig2 = [&be(0)[..], &[48, 0, 1], &be(19), &be(side as u32), &be(side as u32), &be(0), &be(0), &[0, 0, 0]].concat();
    for n in 0..200 {
        jbig2.extend(region(n + 1, side as u32, side as u32));
    }
    let mut more = vec![stream("", &region(1, 64, 64))];
    for k in 0..images {
        let mut fax = vec![0u8; side / 4 + 16];
        fax.iter_mut().enumerate().for_each(|(i, x)| *x = if k % 2 == 0 { 0xFF } else { (i * 73 + k) as u8 });
        let head = format!("/Type/XObject/Subtype/Image/Width {side}/Height {side}/BitsPerComponent 1/ColorSpace/DeviceGray");
        more.push(match k % 4 {
            3 => stream(&format!("{head}/Filter/JBIG2Decode/DecodeParms<</JBIG2Globals 5 0 R>>"), &jbig2),
            t => stream(&format!("{head}/Filter/CCITTFaxDecode/DecodeParms<</K {}/Columns {side}/BlackIs1 true>>", t as i32 - 1), &fax),
        });
    }
    page("0 0 612 792", &format!("/XObject<<{names}>>"), content.as_bytes(), more)
}

/// A JBIG2 picture whose shared data is a Huffman table of `lines` lines, two bits each.
pub fn jbig2_table(lines: usize) -> Vec<u8> {
    let table = [&[0u8][..], &i32::MIN.to_be_bytes(), &i32::MAX.to_be_bytes(), &vec![0u8; lines / 4]].concat();
    let mut shared = vec![0, 0, 0, 0, 53, 0, 0];
    shared.extend((table.len() as u32).to_be_bytes());
    shared.extend(table);
    jbig2_page(&shared, &[])
}

/// The same table after a segment that does not say where it ends, with its end mark also among
/// the places of its pixels: who takes that one for the end finds a harmless segment instead.
pub fn jbig2_hidden_table(lines: usize) -> Vec<u8> {
    let mut shared = vec![0, 0, 0, 1, 38, 0, 1, 255, 255, 255, 255];
    shared.extend([0; 18]);
    shared.extend([0xFF, 0xAC, 0, 0, 0, 0]);
    shared.extend([0, 0, 0, 0, 62, 0, 0, 255, 255, 255, 240]);
    shared.extend([0xFF, 0xAC, 0, 0, 0, 1]);
    let table = [&[0u8][..], &i32::MIN.to_be_bytes(), &i32::MAX.to_be_bytes(), &vec![0u8; lines / 4]].concat();
    shared.extend([0, 0, 0, 2, 53, 0, 0]);
    shared.extend((table.len() as u32).to_be_bytes());
    shared.extend(table);
    jbig2_page(&shared, &[])
}

/// A JBIG2 picture of 64 by 64 with some shared data, and segments of its own after the first.
fn jbig2_page(shared: &[u8], own: &[u8]) -> Vec<u8> {
    let mut data = vec![0, 0, 0, 0, 48, 0, 1, 0, 0, 0, 19, 0, 0, 0, 64, 0, 0, 0, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    data.extend(own);
    page("0 0 612 792", "/XObject<</I 5 0 R>>", b"q 600 0 0 600 0 0 cm /I Do Q", vec![
        stream("/Type/XObject/Subtype/Image/Width 64/Height 64/BitsPerComponent 1/ColorSpace/DeviceGray/Filter/JBIG2Decode/DecodeParms<</JBIG2Globals 6 0 R>>", &data),
        stream("/Filter/FlateDecode", &zlib(shared)),
    ])
}

/// A JBIG2 picture with `n` symbol dictionaries, each asking to keep its state.
pub fn jbig2_dictionaries(n: usize) -> Vec<u8> {
    let mut shared = vec![];
    for k in 0..n as u32 {
        shared.extend((k + 1_000_000).to_be_bytes());
        shared.extend([0, 0, 0]);
        let mut d = vec![2u8, 0, 3, 255, 253, 255, 2, 254, 254, 254];
        d.extend([0; 8]);
        d.extend([0xFF, 0xAC]);
        shared.extend((d.len() as u32).to_be_bytes());
        shared.extend(d);
    }
    jbig2_page(&shared, &[])
}

/// The start of a coded JPEG 2000 picture: its size, that of its tiles, its components, and its
/// coding style (layers, levels, width and height of its blocks, style, precincts).
fn jpx_head((w, h): (u32, u32), (tw, th): (u32, u32), n: u16, (layers, levels, side, style): (u16, u8, u8, u8), precincts: &[u8]) -> Vec<u8> {
    let mut b = vec![0xFF, 0x4F, 0xFF, 0x51];
    b.extend((38 + 3 * n).to_be_bytes());
    b.extend([0, 0]);
    for x in [w, h, 0, 0, tw, th, 0, 0] {
        b.extend(x.to_be_bytes());
    }
    b.extend(n.to_be_bytes());
    b.extend([7, 1, 1].repeat(n as usize));
    b.extend(jpx_style((layers, levels, side, style), precincts));
    // One step for each band, without quantization.
    let steps = 1 + 3 * levels as usize;
    b.extend([0xFF, 0x5C]);
    b.extend((3 + steps as u16).to_be_bytes());
    b.push(0x40);
    b.extend(vec![0x48; steps]);
    b
}
fn jpx_style((layers, levels, side, style): (u16, u8, u8, u8), precincts: &[u8]) -> Vec<u8> {
    let mut b = vec![0xFF, 0x52];
    b.extend((12 + precincts.len() as u16).to_be_bytes());
    b.push(!precincts.is_empty() as u8);
    b.push(0);
    b.extend(layers.to_be_bytes());
    b.extend([0, levels, side, side, style, 1]);
    b.extend(precincts);
    b
}
/// The first part of the first tile, with something in its header.
fn jpx_part(header: &[u8], data: &[u8]) -> Vec<u8> {
    let mut b = vec![0xFF, 0x90, 0, 10, 0, 0];
    b.extend((14 + header.len() as u32 + data.len() as u32).to_be_bytes());
    b.extend([0, 1]);
    b.extend(header);
    b.extend([0xFF, 0x93]);
    b.extend(data);
    b
}
/// A page with a coded picture of that size `times` times (each its own object).
fn jpx_page((w, h): (u32, u32), data: &[u8], times: usize) -> Vec<u8> {
    let names: String = (0..times).map(|k| format!("/I{k} {} 0 R", 5 + k)).collect();
    let content: String = (0..times).map(|k| format!("q 600 0 0 600 0 0 cm /I{k} Do Q\n")).collect();
    let image = stream(&format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/Filter[/FlateDecode/JPXDecode]"), &zlib(data));
    page("0 0 612 792", &format!("/XObject<<{names}>>"), content.as_bytes(), vec![image; times])
}

/// JPEG 2000 pictures of a few bytes that ask for gigabytes, each in its way: tiles, blocks,
/// layers, precincts, and a style that only the header of a tile gives.
pub fn jpx_large() -> Vec<(&'static str, Vec<u8>)> {
    let (big, small) = ((5600, 5600), (64, 64));
    let usual = (1, 5, 4, 0);
    let file = |size, tile, n, style, precincts: &[u8], header: &[u8]| {
        let mut b = jpx_head(size, tile, n, style, precincts);
        b.extend(jpx_part(header, &[0; 64]));
        jpx_page(size, &b, 1)
    };
    vec![
        ("tiles of a pixel", file(big, (1, 1), 3, usual, &[], &[])),
        ("blocks of 4 by 4 in 32 layers", file(big, big, 3, (32, 5, 0, 0), &[], &[])),
        ("precincts of a sample", file(big, big, 3, (1, 1, 4, 0), &[0x11, 0x11], &[])),
        ("a style in the header of a tile", file(big, big, 3, usual, &[], &jpx_style((32, 5, 0, 0), &[]))),
        ("many components", file(small, small, 16_000, usual, &[], &[])),
        ("a size that is not that of the page", {
            let mut b = jpx_head((1 << 20, 1 << 20), (1 << 20, 1 << 20), 3, usual, &[]);
            b.extend(jpx_part(&[], &[0; 64]));
            jpx_page(small, &b, 1)
        }),
    ]
}

/// JPEG 2000 pictures of `side` by `side` with `len` bytes of noise, that ask for many passes.
pub fn jpx_noise(side: u32, len: usize, times: usize) -> Vec<u8> {
    let mut b = jpx_head((side, side), (side, side), 3, (1, 5, 4, 0), &[]);
    let mut x = 1u32;
    let noise: Vec<u8> = (0..len)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            // (Without what looks like a marker.)
            (x >> 24) as u8 & 0xFE
        })
        .collect();
    b.extend(jpx_part(&[], &noise));
    jpx_page((side, side), &b, times)
}

/// `fonts` fonts of two bytes on one program, each used with the last code there is.
pub fn last_codes(fonts: usize) -> Vec<u8> {
    let names: String = (0..fonts).map(|k| format!("/F{k} {} 0 R", 8 + k)).collect();
    let content: String = (0..fonts).map(|k| format!("BT /F{k} 9 Tf 20 {} Td <FFFF> Tj ET\n", k % 700)).collect();
    let mut more = vec![
        stream("/Filter/FlateDecode", &zlib(&squares(30))),
        b"<</Type/FontDescriptor/FontName/ABCDEF+Squares/Flags 32/FontFile2 5 0 R>>".to_vec(),
        b"<</Type/Font/Subtype/CIDFontType2/BaseFont/ABCDEF+Squares/CIDToGIDMap/Identity/DW 600/FontDescriptor 6 0 R>>".to_vec(),
    ];
    more.extend((0..fonts).map(|_| b"<</Type/Font/Subtype/Type0/BaseFont/ABCDEF+Squares/Encoding/Identity-H/DescendantFonts[7 0 R]>>".to_vec()));
    page("0 0 612 792", &format!("/Font<<{names}>>"), content.as_bytes(), more)
}

/// A clip of `sides` sides, a zigzag, and something painted through it `n` times.
pub fn through_a_zigzag(sides: usize, n: usize, paint: &str) -> Vec<u8> {
    let mut c = String::from("q 0 0 m\n");
    for i in 0..sides {
        c.push_str(&format!("{:.2} {} l\n", 612. * i as f64 / sides as f64, if i % 2 == 0 { 700 } else { 60 }));
    }
    c.push_str("612 0 l h W n\n");
    for _ in 0..n {
        c.push_str(paint);
    }
    page("0 0 612 792", "/Shading<</S 5 0 R>>", c.as_bytes(), vec![
        b"<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 612 0]/Extend[true true]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>>>".to_vec(),
    ])
}

/// Forms inside forms that each paint `n` times a gradient with an end, through a round clip.
pub fn small_cuts(n: usize) -> Vec<u8> {
    let c = "q 300 300 m 400 300 400 400 300 400 c 200 400 200 300 300 300 c W n\n".to_string() + &"/S sh\n".repeat(n);
    let mut more = vec![b"<</ShadingType 2/ColorSpace/DeviceRGB/Coords[250 0 350 9]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>>>".to_vec()];
    // Each form paints the next one ten times.
    for k in 0..6 {
        let (body, res) = if k < 5 { ("/F Do ".repeat(10), format!("/XObject<</F {} 0 R>>", 7 + k)) } else { (c.clone(), "/Shading<</S 5 0 R>>".to_string()) };
        more.push(format!("<</Type/XObject/Subtype/Form/BBox[0 0 612 792]/Resources<<{res}>>/Length {}>>stream\n{body}\nendstream", body.len() + 1).into_bytes());
    }
    page("0 0 612 792", "/XObject<</F 6 0 R>>", b"/F Do", more)
}

/// Fills with a pattern that has nothing in its cell.
pub fn empty_tiles(fills: usize) -> Vec<u8> {
    let c = format!("/Pattern cs /P scn\n{}", "0 0 612 792 re f\n".repeat(fills));
    page("0 0 612 792", "/Pattern<</P 5 0 R>>", c.as_bytes(), vec![stream("/PatternType 1/PaintType 1/BBox[0 0 31 40]/XStep 31/YStep 40/Resources<<>>", b"")])
}

/// A CFF font of many glyphs with their CIDs out of order, asked by `fonts` fonts for those it
/// does not have.
pub fn missing_cids(fonts: usize) -> Vec<u8> {
    let names: String = (0..fonts).map(|k| format!("/F{k} {} 0 R", 8 + k)).collect();
    let codes: String = (0x8000..0x8800u32).map(|c| format!("{c:04X}")).collect();
    let content: String = (0..fonts).map(|k| format!("BT /F{k} 9 Tf 20 {} Td <{codes}> Tj ET\n", k % 700)).collect();
    let mut more = vec![
        stream("/Subtype/CIDFontType0C/Filter/FlateDecode", &zlib(&fontfile::samples::cid(0x7000))),
        b"<</Type/FontDescriptor/FontName/ABCDEF+Many/Flags 32/FontFile3 5 0 R>>".to_vec(),
        b"<</Type/Font/Subtype/CIDFontType0/BaseFont/ABCDEF+Many/DW 0/FontDescriptor 6 0 R>>".to_vec(),
    ];
    more.extend((0..fonts).map(|_| b"<</Type/Font/Subtype/Type0/BaseFont/ABCDEF+Many/Encoding/Identity-H/DescendantFonts[7 0 R]>>".to_vec()));
    page("0 0 612 792", &format!("/Font<<{names}>>"), content.as_bytes(), more)
}

/// A drawing (ODG, not a PDF) with `families` families that have `font` for their file, and a
/// text in each of them.
pub fn drawing(font: &[u8], families: usize) -> Vec<u8> {
    let faces: String = (0..families).map(|k| format!("<style:font-face style:name=\"F{k}\" svg:font-family=\"F{k}\"><svg:font-face-src><svg:font-face-uri xlink:href=\"Fonts/a.ttf\" xlink:type=\"simple\"><svg:font-face-format svg:string=\"truetype\"/></svg:font-face-uri></svg:font-face-src></style:font-face>")).collect();
    let styles: String = (0..families).map(|k| format!("<style:style style:name=\"T{k}\" style:family=\"text\"><style:text-properties fo:font-family=\"F{k}\" fo:font-size=\"9pt\"/></style:style>")).collect();
    let text: String = (0..families).map(|k| format!("<text:span text:style-name=\"T{k}\">abc </text:span>")).collect();
    let content = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS}><office:font-face-decls>{faces}</office:font-face-decls><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:drawing><draw:page draw:name="1" draw:master-page-name="M"><draw:frame svg:x="1cm" svg:y="1cm" svg:width="15cm" svg:height="20cm"><draw:text-box><text:p>{text}</text:p></draw:text-box></draw:frame></draw:page></office:drawing></office:body></office:document-content>"#);
    let styles = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS}><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM1"/></office:master-styles></office:document-styles>"#);
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    let stored = o.compression_method(zip::CompressionMethod::Stored);
    let small = o.compression_method(zip::CompressionMethod::Deflated);
    for (n, b, o) in [("mimetype", &b"application/vnd.oasis.opendocument.graphics"[..], stored), ("content.xml", content.as_bytes(), small), ("styles.xml", styles.as_bytes(), small), ("Fonts/a.ttf", font, small)] {
        // Writing to memory does not fail.
        let _ = z.start_file(n, o).and_then(|_| z.write_all(b).map_err(Into::into));
    }
    z.finish().map(|c| c.into_inner()).unwrap_or_default()
}

/// Drawings whose fonts ask for much more than they are: `part` is by how much to divide it.
pub fn drawings(part: u16) -> Vec<(&'static str, Vec<u8>)> {
    use fontfile::samples::{same_glyph, zero_maps};
    vec![
        ("contours without end", drawing(&same_glyph(40_000 / part, 32_000 / part, false), (40 / part as usize).max(2))),
        ("maps of nothing", drawing(&zero_maps((1 << 17) / part as usize), 500 / part as usize)),
        ("one glyph many times", drawing(&same_glyph(65_000 / part, 600, true), (8 / part as usize).max(2))),
    ]
}

/// Text for [`embedded_font`]: letters, a joined pair and one with no meaning.
pub const EMBEDDED: &[u8] = b"BT /F 20 Tf 72 700 Td (abc abc) Tj /G 20 Tf 0 -40 Td <00010002001D> Tj ET";

/// A page with a form (a line of text, a box to tick, two options, a list and a paragraph) and
/// the marks of a reviewer. Not hostile: where the fuzzer starts from for them.
pub fn form() -> Vec<u8> {
    let text = |rect: &str, more: &str| format!("<</Type/Annot/Subtype/Widget/F 4/P 3 0 R/Rect[{rect}]{more}>>").into_bytes();
    let look = |w: u32, h: u32, c: &str| stream(&format!("/Type/XObject/Subtype/Form/BBox[0 0 {w} {h}]/Resources<</Font<</Helv 20 0 R>>/ExtGState<</M<</BM/Multiply>>>>>>"), c.as_bytes());
    let content = b"BT /Helv 12 Tf 72 700 Td (Name:) Tj 0 -30 Td (Agree:) Tj 0 -120 Td (Some words to mark here) Tj ET";
    let mut o = vec![
        b"<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[5 0 R 7 0 R 10 0 R 13 0 R 15 0 R]/DA(/Helv 0 Tf 0 g)/DR<</Font<</Helv 20 0 R/ZaDb 21 0 R>>>>/CO[5 0 R]>>>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Resources<</Font<</Helv 20 0 R>>>>/Contents 4 0 R/Annots[5 0 R 7 0 R 11 0 R 12 0 R 13 0 R 15 0 R 16 0 R 17 0 R 18 0 R 19 0 R]>>".to_vec(),
        stream("", content),
        text("120 695 300 712", "/FT/Tx/T(name)/TU(Your name)/V(Ada Lovelace)/MaxLen 40/DA(/Helv 12 Tf 0 0 1 rg)/AP<</N 6 0 R>>/AA<</K<</S/JavaScript/JS(app.alert\\(1\\))>>>>"),
        look(180, 17, "/Tx BMC q 1 1 178 15 re W n BT /Helv 12 Tf 0 0 1 rg 2 4 Td (Ada Lovelace) Tj ET Q EMC"),
        text("120 665 134 679", "/FT/Btn/T(agree)/V/Yes/AS/Yes/DA(/ZaDb 0 Tf 0 g)/MK<</CA(4)/BC[0]>>/AP<</N<</Yes 8 0 R/Off 9 0 R>>>>"),
        look(14, 14, "0.5 0.5 13 13 re S 3 3 m 11 11 l 3 11 m 11 3 l S"),
        look(14, 14, "0.5 0.5 13 13 re S"),
        b"<</FT/Btn/Ff 49152/T(size)/V/B/Kids[11 0 R 12 0 R]>>".to_vec(),
        text("200 665 214 679", "/Parent 10 0 R/AS/Off/MK<</CA(l)/BC[0]>>/AP<</N<</A 8 0 R/Off 9 0 R>>>>"),
        text("220 665 234 679", "/Parent 10 0 R/AS/B/MK<</CA(l)/BC[0]>>/AP<</N<</B 8 0 R/Off 9 0 R>>>>"),
        text("120 635 300 652", "/FT/Ch/Ff 131072/T(country)/Opt[[(es)(Spain)][(pt)(Portugal)](France)]/V(pt)/DA(/Helv 0 Tf 0 g)/AP<</N 14 0 R>>"),
        look(180, 17, "BT /Helv 11 Tf 0 g 2 4 Td (Portugal) Tj ET"),
        text("72 400 300 500", "/FT/Tx/Ff 4096/T(notes)/Q 1/V<FEFF00410020006C006F006E0067002020AC>/MK<</BG[.9]/BC[0 0 1]/R 0>>/BS<</W 2/S/S>>/DA(/Helv 10 Tf 0 g)"),
        b"<</Type/Annot/Subtype/Highlight/F 4/Rect[72 546 108 562]/C[1 1 0]/T(Ada)/M(D:20261222103000+01'00')/Contents(Check\nthis)/QuadPoints[72 562 108 562 72 546 108 546]/AP<</N 22 0 R>>/Popup 18 0 R>>".to_vec(),
        b"<</Type/Annot/Subtype/Ink/Rect[300 300 400 400]/C[1 0 0]/BS<</W 2>>/InkList[[300 300 350 400 400 300][310 310 390 310]]>>".to_vec(),
        b"<</Type/Annot/Subtype/Popup/Rect[500 500 600 600]/Parent 16 0 R>>".to_vec(),
        b"<</Type/Annot/Subtype/Circle/Rect[400 100 500 200]/C[0 0 1]/IC[0 1 0]/CA .5/Border[0 0 3 [4 2]]>>".to_vec(),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_vec(),
        b"<</Type/Font/Subtype/Type1/BaseFont/ZapfDingbats>>".to_vec(),
    ];
    o.push(stream("/Type/XObject/Subtype/Form/BBox[72 546 108 562]/Resources<</ExtGState<</M<</BM/Multiply>>>>>>", b"/M gs 1 1 0 rg 72 546 36 16 re f"));
    assemble(&o, "")
}

/// How a file is protected: revision, method, bytes of the key, and whether the objects that can
/// go in a compressed one are there.
pub type Way = (&'static str, i64, Method, usize, bool);
pub const WAYS: [Way; 9] = [
    ("RC4, 40 bits", 2, Method::Rc4, 5, false),
    ("RC4, 128 bits", 3, Method::Rc4, 16, false),
    ("RC4 with crypt filters", 4, Method::Rc4, 16, false),
    ("AES-128", 4, Method::Aes128, 16, false),
    ("AES-128, packed", 4, Method::Aes128, 16, true),
    ("AES-256, revision 5", 5, Method::Aes256, 32, false),
    ("AES-256", 6, Method::Aes256, 32, false),
    ("AES-256, packed", 6, Method::Aes256, 32, true),
    ("RC4, 128 bits, packed", 3, Method::Rc4, 16, true),
];

/// The file `b` protected with two passwords, the user's and the owner's, and permissions `p`.
pub fn protected(b: &[u8], (_, r, method, length, packed): Way, passwords: [&str; 2], p: i32) -> Vec<u8> {
    use crate::write::{stream, write};
    let id = b"0123456789abcdef";
    let h = Handler::sample(r, length, method, passwords, p, id);
    let key = Decryptor::open(&h, passwords[0]).expect("its password");
    let f = crate::file::File::open(b.to_vec(), None).expect("a file");
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<String>();
    let mut numbers: Vec<u32> = f.entries().keys().copied().filter(|n| *n > 0).collect();
    numbers.sort_unstable();
    let last = numbers.last().copied().unwrap_or(0);
    let (mut o, mut rows) = (b"%PDF-1.7\n".to_vec(), std::collections::BTreeMap::new());
    let mut put = |n: u32, body: &[u8]| {
        rows.insert(n, (1u8, o.len() as u32, 0u8));
        o.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        o.extend_from_slice(body);
        o.extend_from_slice(b"\nendobj\n");
    };
    let sealed = |x: &Obj, n: u32| {
        let mut v = vec![];
        match crate::file::seal(&key, x, n, 0, 0).expect("it can be encrypted") {
            Obj::Stream(s) => stream(&s, &mut v),
            x => write(&x, &mut v),
        }.expect("it can be written");
        v
    };
    let (mut head, mut inside, mut within) = (String::new(), vec![], vec![]);
    for n in numbers {
        let Some(x) = f.get(n) else { continue };
        if packed && !matches!(*x, Obj::Stream(_)) {
            head += &format!("{n} {} ", inside.len());
            write(&x, &mut inside).expect("it can be written");
            inside.push(b' ');
            within.push(n);
        } else {
            put(n, &sealed(&x, n));
        }
    }
    let (encrypt, pack) = (last + 1, last + 2);
    let filters = match method {
        _ if r < 4 => String::new(),
        m => format!("/CF<</StdCF<</CFM/{}/AuthEvent/DocOpen/Length {length}>>>>/StmF/StdCF/StrF/StdCF", match m { Method::Rc4 => "V2", Method::Aes128 => "AESV2", _ => "AESV3" }),
    };
    let more = if r > 4 { format!("/OE<{}>/UE<{}>/Perms<{}>", hex(&h.oe), hex(&h.ue), hex(&h.perms)) } else { String::new() };
    put(encrypt, format!("<</Filter/Standard/V {}/R {r}/Length {}/P {p}/O<{}>/U<{}>{more}{filters}>>", h.v, length * 8, hex(&h.o), hex(&h.u)).as_bytes());
    let trailer = format!("/Root 1 0 R/Encrypt {encrypt} 0 R/ID[<{0}><{0}>]", hex(id));
    if packed {
        let dict = Dict(vec![(b"Type".to_vec(), Obj::Name(b"ObjStm".to_vec())), (b"N".to_vec(), Obj::Int(within.len() as i64)), (b"First".to_vec(), Obj::Int(head.len() as i64))]);
        put(pack, &sealed(&Obj::Stream(std::rc::Rc::new(Stream { dict, raw: [head.as_bytes(), &inside].concat() })), pack));
        rows.extend(within.iter().enumerate().map(|(k, n)| (*n, (2, pack, k as u8))));
    }
    let at = o.len();
    if packed {
        rows.insert(pack + 1, (1, at as u32, 0));
        let index: String = rows.keys().map(|n| format!("{n} 1 ")).collect();
        let data: Vec<u8> = rows.values().flat_map(|(t, a, k)| [&[*t][..], &a.to_be_bytes(), &[*k]].concat()).collect();
        o.extend_from_slice(format!("{} 0 obj\n<</Type/XRef/Size {}/W[1 4 1]/Index[{index}]{trailer}/Length {}>>stream\n", pack + 1, pack + 2, data.len()).as_bytes());
        o.extend_from_slice(&data);
        o.extend_from_slice(b"\nendstream\nendobj\n");
    } else {
        o.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n");
        for (n, (_, a, _)) in &rows {
            o.extend_from_slice(format!("{n} 1\n{a:010} 00000 n \n").as_bytes());
        }
        o.extend_from_slice(format!("trailer\n<</Size {}{trailer}>>\n", encrypt + 1).as_bytes());
    }
    o.extend_from_slice(format!("startxref\n{at}\n%%EOF\n").as_bytes());
    o
}

/// Fields and annotations that lead to themselves, and one list of them for many pages.
pub fn tangled_annotations(pages: usize, annots: usize) -> Vec<u8> {
    let kids: String = (0..pages).map(|k| format!("{} 0 R ", k + 8)).collect();
    let mut o = vec![
        b"<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R]/NeedAppearances true>>>>".to_vec(),
        format!("<</Type/Pages/Kids[{kids}]/Count {pages}/MediaBox[0 0 612 792]>>").into_bytes(),
        format!("[{}]", "4 0 R 5 0 R 6 0 R ".repeat(annots / 3)).into_bytes(),
        b"<</Subtype/Widget/Rect[0 0 100 100]/FT/Tx/Parent 5 0 R/Kids[5 0 R 4 0 R]/T(a)/V 4 0 R/AP<</N 7 0 R>>>>".to_vec(),
        b"<</Subtype/Widget/Rect[0 0 100 100]/Parent 4 0 R/Kids[4 0 R 5 0 R]/T(b)/AP<</N<</On 7 0 R>>>>/AS/On/MK 5 0 R/Opt 3 0 R>>".to_vec(),
        format!("<</Subtype/Highlight/Rect[0 0 612 792]/Contents({})/QuadPoints[{}]>>", "note ".repeat(4000), "0 700 600 700 0 600 600 600 ".repeat(200)).into_bytes(),
        stream("/Subtype/Form/BBox[0 0 10 10]/Resources<</XObject<</X 7 0 R>>>>", b"0 0 10 10 re f /X Do"),
    ];
    o.extend((0..pages).map(|_| b"<</Type/Page/Parent 2 0 R/Annots 3 0 R>>".to_vec()));
    assemble(&o, "")
}

/// The same annotation many times on each page, compressed with its list and what it points to
/// (object 7) in a few kilobytes.
fn repeated(annotation: &str, more: &str, content: &[u8], pages: usize, times: usize) -> Vec<u8> {
    let list = format!("[{}]", "6 0 R ".repeat(times));
    let inside = format!("{list} {annotation} {more}");
    let head = format!("5 0 6 {} 7 {} ", list.len() + 1, list.len() + annotation.len() + 2);
    let kids: String = (0..pages).map(|k| format!("{} 0 R ", k + 8)).collect();
    let mut o = vec![
        (1, b"<</Type/Catalog/Pages 2 0 R>>".to_vec()),
        (2, format!("<</Type/Pages/Kids[{kids}]/Count {pages}/MediaBox[0 0 612 792]>>").into_bytes()),
        (3, stream("/Filter/FlateDecode", &zlib(content))),
        (4, stream(&format!("/Type/ObjStm/N 3/First {}/Filter/FlateDecode", head.len()), &zlib(format!("{head}{inside}").as_bytes()))),
    ];
    o.extend((0..pages).map(|k| (k + 8, b"<</Type/Page/Parent 2 0 R/Contents 3 0 R/Annots 5 0 R>>".to_vec())));
    // Without a cross-reference: it is looked for.
    let mut b = b"%PDF-1.7\n".to_vec();
    for (n, x) in o {
        b.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        b.extend_from_slice(&x);
        b.extend_from_slice(b"\nendobj\n");
    }
    b.extend_from_slice(b"trailer <</Root 1 0 R>>\n%%EOF\n");
    b
}
/// Annotations that take long to read each time: `size` is that of what they hold.
pub fn slow_annotations(size: usize, pages: usize, times: usize) -> Vec<(&'static str, Vec<u8>)> {
    let highlight = |more: &str| format!("<</Subtype/Highlight/Rect[0 0 9 9]{more}>>");
    let utf16 = format!("<FEFF001B{}>", "0061".repeat(size));
    let path = format!("0 0 m {}f", "1 1 l 2 9 l ".repeat(size / 400));
    vec![
        ("a list of numbers that ends badly", repeated(&highlight("/QuadPoints 7 0 R"), &format!("[{}null]", "0 ".repeat(40_000 - 1)), b"", pages, times)),
        ("lines by hand without points", repeated("<</Subtype/Ink/Rect[0 0 9 9]/InkList 7 0 R>>", &format!("[{}]", "[]".repeat(5000)), b"", pages, times)),
        ("a note that is all language", repeated(&highlight("/Contents 7 0 R"), &utf16, b"", pages, times)),
        ("an author with a long name", repeated(&highlight("/Contents(a)/T 7 0 R/M 7 0 R/CreationDate 7 0 R"), &format!("({})", "a".repeat(size)), b"", pages, times)),
        ("markers on a long path", repeated(&highlight(""), "0", path.as_bytes(), pages, times)),
    ]
}

/// `n` fields that share a list of options, a long text and the page they are in.
pub fn heavy_fields(n: usize, options: usize, value: usize) -> Vec<u8> {
    let refs: String = (0..n).map(|k| format!("{} 0 R ", k + 10)).collect();
    let mut objs = vec![(5, format!("[{refs}]")), (6, format!("[{}]", "[(a)(b)]".repeat(options))), (7, format!("({})", "a b ".repeat(value / 4)))];
    objs.extend((0..n).map(|k| {
        let what = if k % 2 == 0 { "/FT/Ch/Opt 6 0 R/V 7 0 R" } else { "/FT/Tx/Ff 4096/V 7 0 R" };
        (k + 10, format!("<</Subtype/Widget/Rect[0 0 90 90]/T(f{k}){what}>>"))
    }));
    let (mut head, mut body) = (String::new(), String::new());
    for (n, o) in &objs {
        head += &format!("{n} {} ", body.len());
        body += &format!("{o} ");
    }
    let mut b = b"%PDF-1.7\n".to_vec();
    for (n, x) in [
        (1, b"<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields 5 0 R>>>>".to_vec()),
        (2, b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec()),
        (3, b"<</Type/Page/Parent 2 0 R/Annots 5 0 R>>".to_vec()),
        (4, stream(&format!("/Type/ObjStm/N {}/First {}/Filter/FlateDecode", objs.len(), head.len()), &zlib((head + &body).as_bytes()))),
    ] {
        b.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        b.extend_from_slice(&x);
        b.extend_from_slice(b"\nendobj\n");
    }
    b.extend_from_slice(b"trailer <</Root 1 0 R>>\n%%EOF\n");
    b
}

/// All of them, as the fuzzer's seeds (in sizes that keep it fast).
pub fn all() -> Vec<Vec<u8>> {
    vec![
        form(),
        tangled_annotations(20, 60),
        cid_widths(),
        long_to_unicode(),
        streams_without_end(3000),
        object_streams(8),
        many_pages(2000, 2_000),
        nested_forms(1 << 20),
        many_keys(20_000),
        huge_image(),
        huge_numbers(),
        infinite_matrices(),
        many_lines(2000),
        two_inline_images(),
        failing_form(300, 2000),
        failing_palette(300, 2000),
        direct_font(20_000, 2000),
        many_forms(400, 20_000),
        many_trailers(4, 5000),
        tint_images(4, 1000),
        embedded_font(&squares(30), "FontFile2", "", EMBEDDED),
        embedded_font(&fontfile::samples::cff(), "FontFile3", "/Subtype/Type1C", EMBEDDED),
        embedded_font(&fontfile::samples::type1(false), "FontFile", "", EMBEDDED),
        many_fonts(30),
        clips(16, 41),
        patterns(),
        pattern_in_itself(),
        scans(8, 800),
        jbig2_table(1 << 20),
        jbig2_hidden_table(1 << 20),
        jbig2_dictionaries(200),
        jpx_noise(64, 600, 1),
        jpx_page((60, 44), include_bytes!("../tests/fixtures/color.jp2"), 1),
        jpx_page((60, 44), include_bytes!("../tests/fixtures/grey.j2k"), 1),
        last_codes(300),
        through_a_zigzag(1400, 3000, "0 0 612 792 re f\n"),
        through_a_zigzag(1400, 1000, "/S sh\n"),
        through_a_zigzag(1400, 100, "0 300 m 612 310 l S\n"),
        through_a_zigzag(6000, 20, "0 0 612 792 re f 0 300 m 612 310 l S\n"),
        empty_tiles(2000),
        missing_cids(4),
        drawn_font(b"10 0 0 0 10 10 d1 1 0 0 rg 0 0 9 9 re f", b"BT 0 0 1 rg /F 20 Tf 50 700 Td (abcab) Tj ET"),
        // Letters written with themselves, and a drawing used again and again.
        drawn_font(b"10 0 d0 BT /F 5 Tf (bbbb) Tj ET", &b"BT /F 20 Tf 50 700 Td (bbbbbbbb) Tj ET ".repeat(200)),
        packed_twice(40),
        same_content(600, 512),
    ]
    .into_iter()
    .chain(jpx_large().into_iter().map(|(_, b)| b))
    .chain([heavy_fields(20, 30, 400)])
    .chain(WAYS.map(|w| protected(&form(), w, ["", "owner"], -4)))
    .chain(slow_annotations(20_000, 3, 20).into_iter().map(|(_, b)| b))
    .collect()
}

/// The same file with a `/Size` lower than the objects its table has, as a table or a stream.
pub fn short_size(b: &[u8], size: u32, stream: bool) -> Vec<u8> {
    let f = crate::file::File::open(b.to_vec(), None).expect("a good file");
    let mut at: Vec<(u32, usize)> = f.entries().iter().filter_map(|(n, e)| if let crate::file::Entry::At(o) = e { Some((*n, *o)).filter(|x| x.1 != usize::MAX) } else { None }).collect();
    at.sort_unstable();
    let last = at.last().map_or(0, |x| x.0);
    let mut root = vec![];
    crate::write::write(f.trailer.get(b"Root").expect("a catalog"), &mut root).expect("a reference");
    let root = String::from_utf8_lossy(&root).into_owned();
    let mut out = b[..f.chain[0]].to_vec();
    let x = out.len();
    let place = |n: u32| at.iter().find(|a| a.0 == n).map(|a| a.1);
    if stream {
        let mut rows = vec![];
        for n in 0..=last + 1 {
            let o = if n > last { Some(x) } else { place(n) };
            rows.push(o.is_some() as u8);
            rows.extend_from_slice(&(o.unwrap_or(0) as u32).to_be_bytes());
            rows.extend_from_slice(&[0, 0]);
        }
        out.extend_from_slice(format!("{} 0 obj\n<</Type/XRef/Size {size}/W[1 4 2]/Index[0 {}]/Root {root}/Length {}>>stream\n", last + 1, last + 2, rows.len()).as_bytes());
        out.extend_from_slice(&rows);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    } else {
        out.extend_from_slice(format!("xref\n0 {}\n", last + 1).as_bytes());
        for n in 0..=last {
            match place(n) {
                Some(o) => out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes()),
                None => out.extend_from_slice(b"0000000000 65535 f \n"),
            }
        }
        out.extend_from_slice(format!("trailer\n<</Size {size}/Root {root}>>\n").as_bytes());
    }
    out.extend_from_slice(format!("startxref\n{x}\n%%EOF\n").as_bytes());
    out
}
