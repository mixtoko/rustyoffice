//! Paper sizes and margins on offer, the same for Word and Excel.
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Rotated(bool),
    /// Index into `PAPERS`.
    Paper(u8),
    /// Index into `margin_presets`.
    Margins(u8),
    /// Excel only: pages wide and tall to fit into; zero means no limit.
    Fit(Option<(u32, u32)>),
    /// Excel only: gridlines are printed.
    Gridlines(bool),
}

/// Name, width and height in twentieths of a point, Windows paper number.
pub const PAPERS: [(&str, u32, u32, u32); 9] = [
    ("A4", 11906, 16838, 9),
    ("A3", 16838, 23811, 8),
    ("A5", 8391, 11906, 11),
    ("Carta", 12240, 15840, 1),
    ("Oficio", 12240, 20160, 5),
    ("A6", 5953, 8391, 70),
    ("B5", 9978, 14173, 34),
    ("Sobre DL", 6236, 12472, 27),
    ("Sobre C5", 9185, 12983, 28),
];

/// The sizes, in millimetres, of the Windows paper numbers from 1 on: those that a workbook names.
const OFFICE: [(f32, f32); 118] = [
    // Letter, letter small, tabloid, ledger, legal, statement, executive, A3, A4, A4 small.
    (215.9, 279.4), (215.9, 279.4), (279.4, 431.8), (431.8, 279.4), (215.9, 355.6), (139.7, 215.9), (184.15, 266.7), (297., 420.), (210., 297.), (210., 297.),
    // A5, B4 and B5 of Japan, folio, quarto, 10 x 14, 11 x 17, note, envelopes 9 and 10.
    (148., 210.), (257., 364.), (182., 257.), (215.9, 330.2), (215., 275.), (254., 355.6), (279.4, 431.8), (215.9, 279.4), (98.425, 225.425), (104.775, 241.3),
    // Envelopes 11, 12 and 14, sheets C, D and E, envelopes DL, C5, C3 and C4.
    (114.3, 263.525), (120.65, 279.4), (127., 292.1), (431.8, 558.8), (558.8, 863.6), (863.6, 1117.6), (110., 220.), (162., 229.), (324., 458.), (229., 324.),
    // Envelopes C6, C65, B4, B5, B6, Italian, Monarch and 6 3/4, continuous of the USA and of Germany.
    (114., 162.), (114., 229.), (250., 353.), (176., 250.), (176., 125.), (110., 230.), (98.425, 190.5), (92.075, 165.1), (377.825, 279.4), (215.9, 304.8),
    // Continuous legal of Germany, B4, Japanese postcard, 9, 10 and 15 x 11, invitation, two unused, letter extra.
    (215.9, 330.2), (250., 353.), (100., 148.), (228.6, 279.4), (254., 279.4), (381., 279.4), (220., 220.), (0., 0.), (0., 0.), (235.585, 304.8),
    // Legal, tabloid and A4 extra, letter, A4 and letter extra transverse, super A and B, letter and A4 plus.
    (235.585, 381.), (296.926, 457.2), (235.458, 322.326), (215.9, 279.4), (210., 297.), (235.585, 304.8), (227., 356.), (305., 487.), (215.9, 322.326), (210., 330.),
    // A5 and B5 transverse, A3, A5 and B5 extra, A2, A3 and A3 extra transverse, double postcard, A6.
    (148., 210.), (182., 257.), (322., 445.), (174., 235.), (201., 276.), (420., 594.), (297., 420.), (322., 445.), (200., 148.), (105., 148.),
    // Envelopes kaku 2 and 3, chou 3 and 4; letter, A3, A4, A5, B4 and B5 of Japan on their side.
    (240., 332.), (216., 277.), (120., 235.), (90., 205.), (279.4, 215.9), (420., 297.), (297., 210.), (210., 148.), (364., 257.), (257., 182.),
    // On their side: postcard, double one, A6, kaku 2 and 3, chou 3 and 4; B6 of Japan, also on its side; 12 x 11.
    (148., 100.), (148., 200.), (148., 105.), (332., 240.), (277., 216.), (235., 120.), (205., 90.), (128., 182.), (182., 128.), (304.8, 279.4),
    // Envelope you 4, also on its side; those of China: 16K, 32K and big 32K, envelopes 1 to 5.
    (105., 235.), (235., 105.), (146., 215.), (97., 151.), (97., 151.), (102., 165.), (102., 176.), (125., 176.), (110., 208.), (110., 220.),
    // Envelopes 6 to 10; the same on their side, from 16K on.
    (120., 230.), (160., 230.), (120., 309.), (229., 324.), (324., 458.), (215., 146.), (151., 97.), (151., 97.), (165., 102.), (176., 102.),
    (176., 125.), (208., 110.), (220., 110.), (230., 120.), (230., 160.), (309., 120.), (324., 229.), (458., 324.),
];
const MM: f32 = 72. / 25.4;

/// The number of a paper in either orientation, from its size in points.
fn number(width: f32, height: f32) -> Option<usize> {
    let (a, b) = (width.min(height) / MM, width.max(height) / MM);
    // One that lies on its side by itself is not clear once it is said to be landscape.
    OFFICE.iter().position(|p| p.0 > 0. && p.0 <= p.1 && (p.0 - a).abs() < 0.6 && (p.1 - b).abs() < 0.6).map(|i| i + 1)
}
fn length(s: &str) -> Option<f32> {
    let s = s.trim();
    let (n, unit) = s.split_at(s.len().checked_sub(2).filter(|k| s.is_char_boundary(*k))?);
    let k = match unit {
        "mm" => MM,
        "cm" => MM * 10.,
        "in" => 72.,
        "pt" => 1.,
        "pc" | "pi" => 12.,
        _ => return None,
    };
    n.trim().parse::<f32>().ok().map(|v| v * k).filter(|v| (10. ..20_000.).contains(v))
}
/// Countries whose usual paper is Letter, as the Unicode CLDR lists them.
const LETTER: [&str; 14] = ["BZ", "CA", "CL", "CO", "CR", "GT", "MX", "NI", "PA", "PH", "PR", "SV", "US", "VE"];
/// What the country of the machine uses: 0 not known, 1 A4, 2 Letter.
static MACHINE: AtomicU8 = AtomicU8::new(0);

/// The country of the machine, of its locale (`fr_CA.UTF-8`, `es-CO`), when that is what decides the
/// paper: there are more countries than regional settings. `None` leaves it to those.
pub fn set_machine(locale: Option<&str>) {
    MACHINE.store(locale.and_then(country).map_or(0, |c| 1 + LETTER.contains(&c.as_str()) as u8), Ordering::Relaxed);
}
fn country(locale: &str) -> Option<String> {
    let base = locale.split(['.', '@']).next()?;
    base.split(['_', '-']).skip(1).find(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_alphabetic())).map(str::to_ascii_uppercase)
}
/// Whether the paper of the country is Letter and not A4.
pub fn is_letter() -> bool {
    use crate::regional::{selected, Regional};
    match MACHINE.load(Ordering::Relaxed) {
        1 => return false,
        2 => return true,
        _ => {}
    }
    matches!(selected(), Regional::EnUs | Regional::EnCa | Regional::EsMx)
}
/// The paper of the country, index into `PAPERS`.
pub fn usual() -> u8 {
    if is_letter() { 3 } else { 0 }
}
/// Its width and height in twentieths of a point.
pub fn usual_twips() -> (u32, u32) {
    let p = PAPERS[usual() as usize];
    (p.1, p.2)
}
/// The same in points.
pub fn usual_size() -> (f32, f32) {
    if is_letter() { (612., 792.) } else { (595.3, 841.9) }
}
/// Width and height in points of the paper of a `pageSetup`, as it is held. One that does not say it is
/// Letter, whatever the country: that is why Excel leaves it out. That of the country if it is not known.
pub fn of_sheet<S: AsRef<str>>(attr: impl Fn(&str) -> Option<S>) -> (f32, f32) {
    let own = attr("paperWidth").and_then(|v| length(v.as_ref())).zip(attr("paperHeight").and_then(|v| length(v.as_ref())));
    let listed = || {
        let n = attr("paperSize").map_or(Some(1), |n| n.as_ref().trim().parse::<usize>().ok())?;
        let (a, b) = OFFICE.get(n.checked_sub(1)?).filter(|p| p.0 > 0.)?;
        // To tenths: 595.3 x 841.9.
        Some(((a * MM * 10.).round() / 10., (b * MM * 10.).round() / 10.))
    };
    let (a, b) = own.or_else(listed).unwrap_or_else(usual_size);
    if attr("orientation").is_some_and(|o| o.as_ref() == "landscape") { (a.max(b), a.min(b)) } else { (a, b) }
}
/// How a `pageSetup` says a size in points: `paperSize`, and `paperWidth` and `paperHeight` if no
/// number has it. Who does not read these takes it for A4.
pub fn for_sheet(width: f32, height: f32) -> [(&'static str, Option<String>); 3] {
    let n = number(width, height);
    let own = |v: f32| n.is_none().then(|| format!("{}mm", (v / MM * 100.).round() / 100.));
    [("paperSize", Some(n.unwrap_or(9).to_string())), ("paperWidth", own(width.min(height))), ("paperHeight", own(width.max(height)))]
}

/// Name and, in twentieths of a point, top and bottom, then left and right.
/// The sets of margins, top and side. The usual ones are those of a new document, or of a new sheet.
pub fn margin_presets(sheet: bool) -> [(&'static str, u32, u32); 4] {
    let mut v = MARGINS;
    (v[0].1, v[0].2) = match (sheet, is_letter()) {
        (true, _) => (1080, 1008),
        (_, true) => (1440, 1440),
        _ => (1417, 1701),
    };
    v
}
const MARGINS: [(&str, u32, u32); 4] = [("Márgenes normales", 1417, 1701), ("Márgenes estrechos (1,27 cm)", 720, 720), ("Márgenes anchos (5 cm a los lados)", 1417, 2880), ("Márgenes moderados (1,9 cm a los lados)", 1440, 1080)];

/// Paper that matches some measurements in points, in either orientation.
pub fn paper(width: f32, height: f32) -> Option<u8> {
    let (a, b) = (width.min(height) * 20., width.max(height) * 20.);
    PAPERS.iter().position(|p| (p.1 as f32 - a).abs() < 30. && (p.2 as f32 - b).abs() < 30.).map(|i| i as u8)
}
/// Preset that matches some margins in points: top, right, bottom, left.
pub fn margins(m: [f32; 4], sheet: bool) -> Option<u8> {
    let es = |a: f32, b: u32| (a * 20. - b as f32).abs() < 30.;
    margin_presets(sheet).iter().position(|p| es(m[0], p.1) && es(m[2], p.1) && es(m[1], p.2) && es(m[3], p.2)).map(|i| i as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(v: &[(&str, Option<String>)], landscape: bool) -> (f32, f32) {
        of_sheet(|k| if k == "orientation" { landscape.then_some("landscape") } else { v.iter().find(|a| a.0 == k)?.1.as_deref() })
    }
    #[test]
    fn countries_of_letter_paper() {
        // Not through `set_machine`, which is for the whole process.
        let letter = |l| country(l).map(|c| LETTER.contains(&c.as_str()));
        assert_eq!(["fr_CA.UTF-8", "es-CO", "es_CL@x", "en-US", "zh-Hant-TW", "en_DK", "de_DE.UTF-8"].map(letter), [Some(true), Some(true), Some(true), Some(true), Some(false), Some(false), Some(false)]);
        assert_eq!(["es", "C", "C.UTF-8", "", "ca@valencia", "es-419"].map(letter), [None; 6]);
    }
    #[test]
    fn every_paper_on_offer_has_its_number() {
        for p in PAPERS {
            let (w, h) = (p.1 as f32 / 20., p.2 as f32 / 20.);
            assert_eq!(number(w, h), Some(p.3 as usize), "{}", p.0);
            let (a, b) = read(&for_sheet(w, h), false);
            assert_eq!(paper(a, b), paper(w, h), "{}", p.0);
        }
    }
    #[test]
    fn sizes_of_a_sheet_come_back_as_they_were() {
        for (w, h, n) in [(105., 148., "70"), (176., 250., "34"), (182., 257., "13"), (110., 220., "27"), (250., 353., "33"), (100., 150., "9"), (431.8, 279.4, "3"), (377.8, 279.4, "9"), (100., 1000., "9")] {
            let v = for_sheet(w * MM, h * MM);
            assert_eq!((v[0].1.as_deref(), v[1].1.is_some()), (Some(n), n == "9"), "{w} x {h}");
            let (a, b) = read(&v, w > h);
            assert!((a / MM - w).abs() < 0.1 && (b / MM - h).abs() < 0.1, "{w} x {h}: {a} {b}");
        }
        // Nonsense is A4, and so is a number that says nothing.
        for x in ["48", "0", "256", "-1"] {
            assert_eq!(read(&[("paperSize", Some(x.into()))], false), (595.3, 841.9));
        }
        // Without a number it is Letter.
        assert_eq!((read(&[], false), read(&[], true)), ((612., 792.), (792., 612.)));
        assert_eq!(read(&[("paperWidth", Some("10cm".into()))], false), (612., 792.));
        for x in ["", "m", "ñ", "nanmm", "infmm", "-5cm", "1e30in", "0mm", "€€"] {
            assert_eq!(read(&[("paperWidth", Some(x.into())), ("paperHeight", Some("10cm".into())), ("paperSize", Some("9".into()))], true), (841.9, 595.3), "{x}");
        }
    }
}
