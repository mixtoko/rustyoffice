//! The table styles PowerPoint brings. A file that uses one often says only its identifier, so
//! what each part of it looks like has to be known: here it is made by family and colour.

/// Families, by the names PowerPoint gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Factory {
    Themed1,
    Themed2,
    Light1,
    Light2,
    Light3,
    Medium1,
    Medium2,
    Medium3,
    Medium4,
    Dark1,
    Dark2,
}
/// Their identifiers: without an accent and with each of the six; the last family, without one and
/// with them in pairs. The first of the themed ones have names of their own.
const IDS: [(Factory, &[&str]); 11] = [
    (Factory::Themed1, &[
        "{2D5ABB26-0587-4C30-8999-92F81FD0307C}",
        "{3C2FFA5D-87B4-456A-9821-1D502468CF0F}",
        "{284E427A-3D55-4303-BF80-6455036E1DE7}",
        "{69C7853C-536D-4A76-A0AE-DD22124D55A5}",
        "{775DCB02-9BB8-47FD-8907-85C794F793BA}",
        "{35758FB7-9AC5-4552-8A53-C91805E547FA}",
        "{08FB837D-C827-4EFA-A057-4D05807E0F7C}",
    ]),
    (Factory::Themed2, &[
        "{5940675A-B579-460E-94D1-54222C63F5DA}",
        "{D113A9D2-9D6B-4929-AA2D-F23B5EE8CBE7}",
        "{18603FDC-E32A-4AB5-989C-0864C3EAD2B8}",
        "{306799F8-075E-4A3A-A7F6-7FBC6576F1A4}",
        "{E269D01E-BC32-4049-B463-5C60D7B0CCD2}",
        "{327F97BB-C833-4FB7-BDE5-3F7075034690}",
        "{638B1855-1B75-4FBE-930C-398BA8C253C6}",
    ]),
    (Factory::Light1, &[
        "{9D7B26C5-4107-4FEC-AEDC-1716B250A1EF}",
        "{3B4B98B0-60AC-42C2-AFA5-B58CD77FA1E5}",
        "{0E3FDE45-AF77-4B5C-9715-49D594BDF05E}",
        "{C083E6E3-FA7D-4D7B-A595-EF9225AFEA82}",
        "{D27102A9-8310-4765-A935-A1911B00CA55}",
        "{5FD0F851-EC5A-4D38-B0AD-8093EC10F338}",
        "{68D230F3-CF80-4859-8CE7-A43EE81993B5}",
    ]),
    (Factory::Light2, &[
        "{7E9639D4-E3E2-4D34-9284-5A2195B3D0D7}",
        "{69012ECD-51FC-41F1-AA8D-1B2483CD663E}",
        "{72833802-FEF1-4C79-8D5D-14CF1EAF98D9}",
        "{F2DE63D5-997A-4646-A377-4702673A728D}",
        "{17292A2E-F333-43FB-9621-5CBBE7FDCDCB}",
        "{5A111915-BE36-4E01-A7E5-04B1672EAD32}",
        "{912C8C85-51F0-491E-9774-3900AFEF0FD7}",
    ]),
    (Factory::Light3, &[
        "{616DA210-FB5B-4158-B5E0-FEB733F419BA}",
        "{BC89EF96-8CEA-46FF-86C4-4CE0E7609802}",
        "{5DA37D80-6434-44D0-A028-1B22A696006F}",
        "{8799B23B-EC83-4686-B30A-512413B5E67A}",
        "{ED083AE6-46FA-4A59-8FB0-9F97EB10719F}",
        "{BDBED569-4797-4DF1-A0F4-6AAB3CD982D8}",
        "{E8B1032C-EA38-4F05-BA0D-38AFFFC7BED3}",
    ]),
    (Factory::Medium1, &[
        "{793D81CF-94F2-401A-BA57-92F5A7B2D0C5}",
        "{B301B821-A1FF-4177-AEE7-76D212191A09}",
        "{9DCAF9ED-07DC-4A11-8D7F-57B35C25682E}",
        "{1FECB4D8-DB02-4DC6-A0A2-4F2EBAE1DC90}",
        "{1E171933-4619-4E11-9A3F-F7608DF75F80}",
        "{FABFCF23-3B69-468F-B69F-88F6DE6A72F2}",
        "{10A1B5D5-9B99-4C35-A422-299274C87663}",
    ]),
    (Factory::Medium2, &[
        "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}",
        "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}",
        "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}",
        "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}",
        "{00A15C55-8517-42AA-B614-E9B94910E393}",
        "{7DF18680-E054-41AD-8BC1-D1AEF772440D}",
        "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}",
    ]),
    (Factory::Medium3, &[
        "{8EC20E35-A176-4012-BC5E-935CFFF8708E}",
        "{6E25E649-3F16-4E02-A733-19D2CDBF48F0}",
        "{85BE263C-DBD7-4A20-BB59-AAB30ACAA65A}",
        "{EB344D84-9AFB-497E-A393-DC336BA19D2E}",
        "{EB9631B5-78F2-41C9-869B-9F39066F8104}",
        "{74C1A8A3-306A-4EB7-A6B1-4F7E0EB9C5D6}",
        "{2A488322-F2BA-4B5B-9748-0D474271808F}",
    ]),
    (Factory::Medium4, &[
        "{D7AC3CCA-C797-4891-BE02-D94E43425B78}",
        "{69CF1AB2-1976-4502-BF36-3FF5EA218861}",
        "{8A107856-5554-42FB-B03E-39F5DBC370BA}",
        "{0505E3EF-67EA-436B-97B2-0124C06EBD24}",
        "{C4B1156A-380E-4F78-BDF5-A606A8083BF9}",
        "{22838BEF-8BB2-4498-84A7-C5851F593DF1}",
        "{16D9F66E-5EB9-4882-86FB-DCBF35E3C3E4}",
    ]),
    (Factory::Dark1, &[
        "{E8034E78-7F5D-4C2E-B375-FC64B27BC917}",
        "{125E5076-3810-47DD-B79F-674D7AD40C01}",
        "{37CE84F3-28C3-443E-9E96-99CF82512B78}",
        "{D03447BB-5D67-496B-8E87-E561075AD55C}",
        "{E929F9F4-4A8F-4326-A1B4-22849713DDAB}",
        "{8FD4443E-F989-4FC4-A0C8-D5A2AF1F390B}",
        "{AF606853-7671-496A-8E4F-DF71F8EC918B}",
    ]),
    (Factory::Dark2, &[
        "{5202B0CA-FC54-4496-8BCA-5EF66A818D29}",
        "{0660B408-B3CF-4A94-85FC-2B1E0A45F4A2}",
        "{91EBBBCC-DAD2-459C-BE2E-F6DE35CF9A28}",
        "{46F890A9-2807-4EBB-B81D-B2AA78EC7F39}",
    ]),
];

fn of(id: &str) -> Option<(Factory, usize)> {
    let id = id.trim();
    IDS.iter().find_map(|(f, v)| Some((*f, v.iter().position(|i| i.eq_ignore_ascii_case(id))?)))
}
/// What PowerPoint calls it.
fn name(f: Factory, accent: usize) -> String {
    let (kind, n) = match f {
        Factory::Themed1 if accent == 0 => return "No Style, No Grid".into(),
        Factory::Themed2 if accent == 0 => return "No Style, Table Grid".into(),
        Factory::Themed1 => ("Themed", 1),
        Factory::Themed2 => ("Themed", 2),
        Factory::Light1 => ("Light", 1),
        Factory::Light2 => ("Light", 2),
        Factory::Light3 => ("Light", 3),
        Factory::Medium1 => ("Medium", 1),
        Factory::Medium2 => ("Medium", 2),
        Factory::Medium3 => ("Medium", 3),
        Factory::Medium4 => ("Medium", 4),
        Factory::Dark1 => ("Dark", 1),
        Factory::Dark2 => ("Dark", 2),
    };
    let of = match (f, accent) {
        (_, 0) => String::new(),
        (Factory::Dark2, a) => format!(" - Accent {}/Accent {}", a * 2 - 1, a * 2),
        (_, a) => format!(" - Accent {a}"),
    };
    format!("{kind} Style {n}{of}")
}

/// A colour of the theme, with a change of it (`tint=20000`) if there is any.
fn color(c: &str, change: &str) -> String {
    match change.split_once('=') {
        Some((k, v)) => format!("<a:schemeClr val=\"{c}\"><a:{k} val=\"{v}\"/></a:schemeClr>"),
        None => format!("<a:schemeClr val=\"{c}\"/>"),
    }
}
fn fill(c: &str, change: &str) -> String {
    format!("<a:fill><a:solidFill>{}</a:solidFill></a:fill>", color(c, change))
}
const NO_FILL: &str = "<a:fill><a:noFill/></a:fill>";
/// Lines of those sides (`left right`), in the order of the format: of a width, and double or not.
fn line(sides: &str, w: u32, kind: &str, c: &str) -> String {
    sides.split(' ').map(|k| format!("<a:{k}><a:ln w=\"{w}\" cmpd=\"{kind}\"><a:solidFill>{}</a:solidFill></a:ln></a:{k}>", color(c, ""))).collect()
}
/// Those of a kind of line of the theme.
fn themed(sides: &str, i: u8, c: &str, change: &str) -> String {
    sides.split(' ').map(|k| format!("<a:{k}><a:lnRef idx=\"{i}\">{}</a:lnRef></a:{k}>", color(c, change))).collect()
}
fn none(sides: &str) -> String {
    sides.split(' ').map(|k| format!("<a:{k}><a:ln><a:noFill/></a:ln></a:{k}>")).collect()
}
const AROUND: &str = "left right top bottom";
const INSIDE: &str = "insideH insideV";
const ALL: &str = "left right top bottom insideH insideV";

/// `a:tblStyle` of one of them.
pub(super) fn definition(id: &str) -> Option<String> {
    let (family, accent) = of(id)?;
    let accents = ["accent1", "accent2", "accent3", "accent4", "accent5", "accent6"];
    // Without an accent, the colour of the text; the light ones call it by its other name.
    let light = matches!(family, Factory::Themed1 | Factory::Themed2 | Factory::Light1 | Factory::Light2 | Factory::Light3);
    let base = if light { "tx1" } else { "dk1" };
    let a = match (family, accent) {
        (_, 0) => base,
        (Factory::Dark2, k) => accents[k * 2 - 2],
        (_, k) => accents[k - 1],
    };
    let mut o = String::new();
    // A part: its text, bold or not and of a colour or that of the whole table, its lines and its fill.
    let mut part = |k: &str, bold: bool, text: &str, lines: String, back: &str| {
        let b = if bold { " b=\"on\"" } else { "" };
        let t = match text {
            "" if bold => format!("<a:tcTxStyle{b}/>"),
            "" => String::new(),
            c => format!("<a:tcTxStyle{b}><a:fontRef idx=\"minor\"><a:scrgbClr r=\"0\" g=\"0\" b=\"0\"/></a:fontRef>{}</a:tcTxStyle>", color(c, "")),
        };
        o += &format!("<a:{k}>{t}<a:tcStyle><a:tcBdr>{lines}</a:tcBdr>{back}</a:tcStyle></a:{k}>");
    };
    let no = String::new;
    let bands = |part: &mut dyn FnMut(&str, bool, &str, String, &str), back: &str| {
        part("band1H", false, "", no(), back);
        part("band1V", false, "", no(), back);
    };
    let mut behind = String::new();
    match family {
        Factory::Themed1 if accent == 0 => part("wholeTbl", false, "tx1", none(ALL), NO_FILL),
        Factory::Themed2 if accent == 0 => part("wholeTbl", false, "tx1", line(ALL, 12_700, "sng", "tx1"), NO_FILL),
        Factory::Themed1 => {
            behind = format!("<a:tblBg><a:fillRef idx=\"2\">{0}</a:fillRef><a:effectRef idx=\"1\">{0}</a:effectRef></a:tblBg>", color(a, ""));
            part("wholeTbl", false, "dk1", themed(ALL, 1, a, ""), NO_FILL);
            part("band1H", false, "", no(), &fill(a, "alpha=40000"));
            part("band1V", false, "", themed("top bottom", 1, a, ""), &fill(a, "alpha=40000"));
            part("lastCol", true, "", themed("left", 2, a, "") + &themed("right top bottom insideH", 1, a, "") + &none("insideV"), "");
            part("firstCol", true, "", themed("left", 1, a, "") + &themed("right", 2, a, "") + &themed("top bottom insideH", 1, a, "") + &none("insideV"), "");
            part("lastRow", true, "", themed("left right", 1, a, "") + &themed("top bottom", 2, a, "") + &none(INSIDE), NO_FILL);
            part("firstRow", true, "lt1", themed("left right top", 1, a, "") + &themed("bottom", 2, "lt1", "") + &none(INSIDE), &fill(a, ""));
        }
        Factory::Themed2 => {
            behind = format!("<a:tblBg><a:fillRef idx=\"3\">{0}</a:fillRef><a:effectRef idx=\"3\">{0}</a:effectRef></a:tblBg>", color(a, ""));
            part("wholeTbl", false, "lt1", themed(AROUND, 1, a, "tint=50000") + &none(INSIDE), NO_FILL);
            bands(&mut part, &fill("lt1", "alpha=20000"));
            part("lastCol", true, "", themed("left", 2, "lt1", ""), "");
            part("firstCol", true, "", themed("right", 2, "lt1", ""), "");
            part("lastRow", true, "", themed("top", 2, "lt1", ""), "");
            part("seCell", false, "", none("left top"), "");
            part("swCell", false, "", none("right top"), "");
            part("firstRow", true, "", themed("bottom", 3, "lt1", ""), "");
            part("neCell", false, "", none("left"), "");
            part("nwCell", false, "", none("right"), "");
        }
        Factory::Light1 => {
            part("wholeTbl", false, "tx1", none("left right") + &line("top bottom", 12_700, "sng", a) + &none(INSIDE), NO_FILL);
            bands(&mut part, &fill(a, "alpha=20000"));
            part("lastCol", true, "", no(), "");
            part("firstCol", true, "", no(), "");
            part("lastRow", true, "", line("top", 12_700, "sng", a), NO_FILL);
            part("firstRow", true, "", line("bottom", 12_700, "sng", a), NO_FILL);
        }
        Factory::Light2 => {
            part("wholeTbl", false, "tx1", themed(AROUND, 1, a, "") + &none(INSIDE), NO_FILL);
            part("band1H", false, "", themed("top bottom", 1, a, ""), "");
            part("band1V", false, "", themed("left right", 1, a, ""), "");
            part("band2V", false, "", themed("left right", 1, a, ""), "");
            part("lastCol", true, "", no(), "");
            part("firstCol", true, "", no(), "");
            part("lastRow", true, "", line("top", 50_800, "dbl", a), "");
            part("firstRow", true, "bg1", no(), &format!("<a:fillRef idx=\"1\">{}</a:fillRef>", color(a, "")));
        }
        Factory::Light3 => {
            part("wholeTbl", false, "tx1", line(ALL, 12_700, "sng", a), NO_FILL);
            bands(&mut part, &fill(a, "alpha=20000"));
            part("lastCol", true, "", no(), "");
            part("firstCol", true, "", no(), "");
            part("lastRow", true, "", line("top", 50_800, "dbl", a), NO_FILL);
            part("firstRow", true, a, line("bottom", 25_400, "sng", a), NO_FILL);
        }
        Factory::Medium1 => {
            part("wholeTbl", false, "dk1", line("left right top bottom insideH", 12_700, "sng", a) + &none("insideV"), &fill("lt1", ""));
            bands(&mut part, &fill(a, "tint=20000"));
            part("lastCol", true, "", no(), "");
            part("firstCol", true, "", no(), "");
            part("lastRow", true, "", line("top", 50_800, "dbl", a), &fill("lt1", ""));
            part("firstRow", true, "lt1", no(), &fill(a, ""));
        }
        Factory::Medium2 => {
            part("wholeTbl", false, "dk1", line(ALL, 12_700, "sng", "lt1"), &fill(a, "tint=20000"));
            bands(&mut part, &fill(a, "tint=40000"));
            part("lastCol", true, "lt1", no(), &fill(a, ""));
            part("firstCol", true, "lt1", no(), &fill(a, ""));
            part("lastRow", true, "lt1", line("top", 38_100, "sng", "lt1"), &fill(a, ""));
            part("firstRow", true, "lt1", line("bottom", 38_100, "sng", "lt1"), &fill(a, ""));
        }
        Factory::Medium3 => {
            part("wholeTbl", false, "dk1", none("left right") + &line("top bottom", 25_400, "sng", "dk1") + &none(INSIDE), &fill("lt1", ""));
            bands(&mut part, &fill("dk1", "tint=20000"));
            part("lastCol", true, "lt1", no(), &fill(a, ""));
            part("firstCol", true, "lt1", no(), &fill(a, ""));
            part("lastRow", true, "", line("top", 50_800, "dbl", "dk1"), &fill("lt1", ""));
            // The corners below are of the last row, which is not dark.
            part("seCell", true, "dk1", no(), "");
            part("swCell", true, "dk1", no(), "");
            part("firstRow", true, "lt1", line("bottom", 25_400, "sng", "dk1"), &fill(a, ""));
        }
        Factory::Medium4 => {
            part("wholeTbl", false, "dk1", line(ALL, 12_700, "sng", a), &fill(a, "tint=20000"));
            bands(&mut part, &fill(a, "tint=40000"));
            part("lastCol", true, "", no(), "");
            part("firstCol", true, "", no(), "");
            part("lastRow", true, "", line("top", 25_400, "sng", a), &fill(a, "tint=20000"));
            part("firstRow", true, a, no(), &fill(a, "tint=20000"));
        }
        Factory::Dark1 => {
            // Of an accent, darker and darker; without one, a black that is less and less so.
            let (text, whole, band, side, last) = if accent == 0 { ("dk1", "tint=20000", "tint=40000", "tint=60000", "tint=60000") } else { ("lt1", "", "shade=60000", "shade=60000", "shade=40000") };
            part("wholeTbl", false, text, none(ALL), &fill(a, whole));
            bands(&mut part, &fill(a, band));
            part("lastCol", true, "", line("left", 25_400, "sng", "lt1"), &fill(a, side));
            part("firstCol", true, "", line("right", 25_400, "sng", "lt1"), &fill(a, side));
            part("lastRow", true, "", line("top", 25_400, "sng", "lt1"), &fill(a, last));
            part("seCell", false, "", none("left"), "");
            part("swCell", false, "", none("right"), "");
            part("firstRow", true, if accent == 0 { "lt1" } else { "" }, line("bottom", 25_400, "sng", "lt1"), &fill("dk1", ""));
            part("neCell", false, "", none("left"), "");
            part("nwCell", false, "", none("right"), "");
        }
        Factory::Dark2 => {
            part("wholeTbl", false, "dk1", none(ALL), &fill(a, "tint=20000"));
            bands(&mut part, &fill(a, "tint=40000"));
            part("lastCol", true, "", no(), "");
            part("firstCol", true, "", no(), "");
            part("lastRow", true, "", line("top", 50_800, "dbl", "dk1"), &fill(a, "tint=20000"));
            part("firstRow", true, "lt1", no(), &fill(if accent == 0 { "dk1" } else { accents[accent * 2 - 1] }, ""));
        }
    }
    Some(format!("<a:tblStyle styleId=\"{}\" styleName=\"{}\">{behind}{o}</a:tblStyle>", id.trim(), name(family, accent)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::Node;

    #[test]
    fn all_of_them() {
        let all: Vec<&str> = IDS.iter().flat_map(|f| f.1).copied().collect();
        let mut names = std::collections::BTreeSet::new();
        for id in &all {
            let n = Node::read(definition(&id.to_lowercase()).unwrap().as_bytes()).unwrap();
            assert!(names.insert(n.attr("styleName").unwrap().to_string()), "{id}");
            // In the order of the format, and the lines of each part too.
            let order = ["tblBg", "wholeTbl", "band1H", "band2H", "band1V", "band2V", "lastCol", "firstCol", "lastRow", "seCell", "swCell", "firstRow", "neCell", "nwCell"];
            let places: Vec<usize> = n.children.iter().map(|c| order.iter().position(|o| c.is(o)).unwrap()).collect();
            assert!(places.is_sorted(), "{id} {places:?}");
            for b in n.children.iter().filter_map(|c| c.path(&["tcStyle", "tcBdr"])) {
                let sides: Vec<usize> = b.children.iter().map(|c| ALL.split(' ').position(|o| c.is(o)).unwrap()).collect();
                assert!(sides.windows(2).all(|w| w[0] < w[1]), "{id} {sides:?}");
            }
        }
        assert_eq!((all.len(), names.len()), (74, 74));
        let called = |id| name(of(id).unwrap().0, of(id).unwrap().1);
        assert_eq!(called("{08FB837D-C827-4EFA-A057-4D05807E0F7C}"), "Themed Style 1 - Accent 6");
        assert_eq!(called("{37CE84F3-28C3-443E-9E96-99CF82512B78}"), "Dark Style 1 - Accent 2");
        assert_eq!(called("{91EBBBCC-DAD2-459C-BE2E-F6DE35CF9A28}"), "Dark Style 2 - Accent 3/Accent 4");
        assert!(definition("{00000000-0000-0000-0000-000000000000}").is_none());
    }
}
