//! What PDF/A-2b asks for on top of a normal file: metadata as XMP, the colour profile and an
//! identifier. The fonts are always embedded and nothing refers to anything outside.
use crate::options::date;
use crate::{Options, Writer};
use std::fmt::Write;

/// Writes the metadata and, for an archive, the profile; returns their entries for the
/// catalog. `ua`: the file says it follows PDF/UA-1.
pub(crate) fn catalog(w: &mut Writer, op: &Options, archive: bool, ua: bool) -> String {
    let xmp = w.finish_stream("/Type/Metadata/Subtype/XML", metadata(op, archive, ua).as_bytes());
    if !archive {
        return format!("/Metadata {xmp} 0 R");
    }
    let icc = w.stream("/N 3/Alternate/DeviceRGB", &srgb());
    let intent = w.object(&format!("<</Type/OutputIntent/S/GTS_PDFA1/OutputConditionIdentifier(sRGB IEC61966-2.1)/Info(sRGB IEC61966-2.1)/RegistryName(http://www.color.org)/DestOutputProfile {icc} 0 R>>"));
    format!("/Metadata {xmp} 0 R/OutputIntents[{intent} 0 R]")
}
/// The little speech balloon of a comment.
pub(crate) fn note_drawing(w: &mut Writer) -> usize {
    w.stream("/Type/XObject/Subtype/Form/BBox[0 0 16 16]/Resources<<>>", b"1 .82 .2 rg .4 .33 .08 RG .8 w 1 4 14 11 re B 4 4 m 4 1 l 8 4 l B 3.5 12 m 12.5 12 l 3.5 9.5 m 12.5 9.5 l 3.5 7 m 9 7 l S")
}
/// Thirty-two hexadecimal digits that change with the content.
pub(crate) fn identifier(positions: &[usize], op: &Options) -> String {
    let mut h = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58du128;
    let mut add = |b: &[u8]| b.iter().for_each(|b| h = (h ^ *b as u128).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b));
    positions.iter().for_each(|p| add(&p.to_le_bytes()));
    add(op.title.as_bytes());
    add(&op.created.unwrap_or(0).to_le_bytes());
    if let Some(k) = &op.lock {
        add(k.dictionary().as_bytes());
    }
    format!("{h:032X}")
}

fn xml(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.trim().chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => o.push(' '),
            c => o.push(c),
        }
    }
    o
}
/// The same as the information dictionary, which must agree with it.
fn metadata(op: &Options, archive: bool, ua: bool) -> String {
    let mut s = String::from("<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n");
    if archive && ua {
        // PDF/A only allows the properties it knows, or those described like this.
        s += "<rdf:Description rdf:about=\"\" xmlns:pdfaExtension=\"http://www.aiim.org/pdfa/ns/extension/\" xmlns:pdfaSchema=\"http://www.aiim.org/pdfa/ns/schema#\" xmlns:pdfaProperty=\"http://www.aiim.org/pdfa/ns/property#\">\n<pdfaExtension:schemas><rdf:Bag><rdf:li rdf:parseType=\"Resource\"><pdfaSchema:schema>PDF/UA identification schema</pdfaSchema:schema><pdfaSchema:namespaceURI>http://www.aiim.org/pdfua/ns/id/</pdfaSchema:namespaceURI><pdfaSchema:prefix>pdfuaid</pdfaSchema:prefix><pdfaSchema:property><rdf:Seq><rdf:li rdf:parseType=\"Resource\"><pdfaProperty:name>part</pdfaProperty:name><pdfaProperty:valueType>Integer</pdfaProperty:valueType><pdfaProperty:category>internal</pdfaProperty:category><pdfaProperty:description>Part of PDF/UA standard</pdfaProperty:description></rdf:li></rdf:Seq></pdfaSchema:property></rdf:li></rdf:Bag></pdfaExtension:schemas>\n</rdf:Description>\n";
    }
    s += "<rdf:Description rdf:about=\"\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\" xmlns:pdfuaid=\"http://www.aiim.org/pdfua/ns/id/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\">\n";
    if archive {
        s += "<pdfaid:part>2</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance>\n";
    }
    if ua {
        s += "<pdfuaid:part>1</pdfuaid:part>\n";
    }
    s += "<dc:format>application/pdf</dc:format>\n";
    let alt = |k: &str, v: &str| format!("<dc:{k}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:{k}>\n", xml(v));
    s += &alt("title", &op.title);
    if !op.author.trim().is_empty() {
        let _ = writeln!(s, "<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>", xml(&op.author));
    }
    if !op.subject.trim().is_empty() {
        s += &alt("description", &op.subject);
    }
    if !op.keywords.trim().is_empty() {
        let _ = writeln!(s, "<pdf:Keywords>{}</pdf:Keywords>", xml(&op.keywords));
    }
    s += "<pdf:Producer>RustyOffice</pdf:Producer>\n";
    if let Some([y, m, d, h, min, sec]) = op.created.map(date) {
        let _ = writeln!(s, "<xmp:CreateDate>{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{sec:02}Z</xmp:CreateDate>");
    }
    s + "</rdf:Description>\n</rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>"
}

/// An ICC profile (version 2.1, for displays) of the sRGB colour space.
fn srgb() -> Vec<u8> {
    let xyz = |v: [f64; 3]| {
        let mut b = b"XYZ \0\0\0\0".to_vec();
        v.iter().for_each(|x| b.extend(((x * 65536.).round() as i32).to_be_bytes()));
        b
    };
    let name = b"sRGB\0";
    let mut desc = b"desc\0\0\0\0".to_vec();
    desc.extend((name.len() as u32).to_be_bytes());
    desc.extend(name);
    // No Unicode nor Macintosh versions of the name.
    desc.extend([0; 4 + 4 + 2 + 1 + 67]);
    let mut curve = b"curv\0\0\0\0".to_vec();
    curve.extend(1024u32.to_be_bytes());
    for i in 0..1024 {
        let v = i as f64 / 1023.;
        let l = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        curve.extend(((l * 65535.).round() as u16).to_be_bytes());
    }
    // Primaries and white, adapted to D50 as the format wants them.
    let tags: [(&[u8; 4], Vec<u8>); 7] = [
        (b"desc", desc),
        (b"cprt", b"text\0\0\0\0Public domain\0".to_vec()),
        (b"wtpt", xyz([0.9642, 1., 0.8249])),
        (b"rXYZ", xyz([0.43607, 0.22249, 0.01392])),
        (b"gXYZ", xyz([0.38515, 0.71687, 0.09708])),
        (b"bXYZ", xyz([0.14307, 0.06061, 0.7141])),
        (b"rTRC", curve),
    ];
    let count = tags.len() + 2;
    let (mut table, mut data) = (vec![], vec![]);
    let start = 128 + 4 + 12 * count;
    for (k, v) in &tags {
        while data.len() % 4 != 0 {
            data.push(0);
        }
        // The three channels share the curve.
        let names: &[&[u8; 4]] = if *k == b"rTRC" { &[b"rTRC", b"gTRC", b"bTRC"] } else { &[k] };
        for n in names {
            table.extend(*n);
            table.extend(((start + data.len()) as u32).to_be_bytes());
            table.extend((v.len() as u32).to_be_bytes());
        }
        data.extend(v);
    }
    while data.len() % 4 != 0 {
        data.push(0);
    }
    let mut p = vec![];
    p.extend(((start + data.len()) as u32).to_be_bytes());
    p.extend([0; 4]);
    p.extend([2, 0x10, 0, 0]);
    p.extend(b"mntrRGB XYZ ");
    // 21 December 2026.
    [2026u16, 12, 21, 0, 0, 0].iter().for_each(|x| p.extend(x.to_be_bytes()));
    p.extend(b"acsp");
    p.resize(68, 0);
    [0.9642f64, 1., 0.8249].iter().for_each(|x| p.extend(((x * 65536.).round() as i32).to_be_bytes()));
    p.resize(128, 0);
    p.extend((count as u32).to_be_bytes());
    p.extend(table);
    p.extend(data);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_profile_is_well_formed() {
        let p = srgb();
        let u = |i: usize| u32::from_be_bytes(p[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!((u(0), &p[36..40], u(128)), (p.len(), &b"acsp"[..], 9));
        for i in 0..9 {
            let (at, len) = (u(132 + 12 * i + 4), u(132 + 12 * i + 8));
            assert!(at % 4 == 0 && at + len <= p.len());
        }
    }
    #[test]
    fn metadata_is_escaped() {
        let m = metadata(&Options { title: "A & <B>\u{1}".into(), created: Some(1_000_000_000), ..Default::default() }, true, false);
        assert!(m.contains("<pdfaid:part>2") && !m.contains("<pdfuaid:part>"));
        let ua = metadata(&Options::default(), false, true);
        assert!(ua.contains("<pdfuaid:part>1") && !ua.contains("<pdfaid:part>") && !ua.contains("pdfaExtension"));
        assert!(metadata(&Options::default(), true, true).contains("<pdfaSchema:prefix>pdfuaid"));
        assert!(m.contains("A &amp; &lt;B&gt; <") && m.contains("2001-09-09T01:46:40Z"), "{m}");
        assert_eq!(date(1_709_164_800), [2024, 2, 29, 0, 0, 0]);
    }
}
