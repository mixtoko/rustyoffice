//! What Word says and OpenDocument has no word for, carried through an ODT as it was. The other way
//! round is `kept`.
//!
//! Beside the nearest thing that ODF knows goes what the DOCX said (`ro:word`), and it is put back
//! where it was. Only what is in these tables is taken, in one direction and in the other: a file can
//! have anything written in there.
use crate::allowance;
use super::dom::{xml_escape, E, H};
use std::fmt::Write;
use std::sync::Arc;

/// How an element goes back over what is written there now.
#[derive(Clone, Copy)]
enum How {
    /// In the place of the one with its name.
    Whole,
    /// Its children with those that are there.
    Inside,
    /// Only these attributes, on those that it has.
    Attrs(&'static [&'static str]),
}
use How::{Attrs, Inside, Whole};

/// What is taken from an element of a DOCX, and the order that Word wants in it.
pub struct Place {
    rows: &'static [(&'static str, How)],
    order: &'static [&'static str],
}

/// Of something that goes with the letters, and not of how they are: a tab to a side of the page, and
/// a break that goes on under what is beside it.
pub const PLACED_TAB: &str = "ro:ptab";
pub const CLEARED: &str = "ro:clear";
/// All of a frame in only one element, which is ours.
pub const FRAMED: &str = "ro:framed";
pub const LOCKS: [&str; 9] = ["noGrp", "noDrilldown", "noSelect", "noChangeAspect", "noMove", "noResize", "noRot", "noCrop", "noAdjustHandles"];
static FRAME: Place = Place {
    rows: &[(FRAMED, Attrs(&["locked", "layoutInCell", "allowOverlap", "title", "hidden", "decorative", "locks", "relw", "relh", "posh", "posv", "halign", "valign", "wrap", "numCol", "spcCol", "vertOverflow", "horzOverflow", "upright", "cmpd"]))],
    order: &[],
};
pub static CONTROL: Place = Place {
    rows: &[("w:temporary", Whole), ("w:dataBinding", Whole), ("w15:dataBinding", Whole), ("w15:color", Whole), ("w15:appearance", Whole), ("w:text", Attrs(&["w:multiLine"])), ("w:group", Whole), ("w14:checkbox", Whole)],
    #[rustfmt::skip]
    order: &[
        "w:rPr", "w:alias", "w:tag", "w:lock", "w:placeholder", "w:temporary", "w:showingPlcHdr", "w15:dataBinding", "w:dataBinding", "w15:color", "w15:appearance",
        "w:comboBox", "w:date", "w:dropDownList", "w:text", "w:group", "w14:checkbox",
    ],
};

pub static LETTERS: Place = Place {
    rows: &[
        ("w:snapToGrid", Whole),
        ("w:webHidden", Whole),
        ("w:effect", Whole),
        ("w:shd", Whole),
        ("w:fitText", Whole),
        ("w:rtl", Whole),
        ("w:cs", Whole),
        ("w:eastAsianLayout", Attrs(&["w:id", "w:combine", "w:combineBrackets"])),
        ("w:specVanish", Whole),
        ("w14:glow", Whole),
        ("w14:shadow", Whole),
        ("w14:reflection", Whole),
        ("w14:textOutline", Whole),
        ("w14:textFill", Whole),
        ("w14:scene3d", Whole),
        ("w14:props3d", Whole),
        ("w14:ligatures", Whole),
        ("w14:cntxtAlts", Whole),
        (PLACED_TAB, Attrs(&["w:relativeTo", "w:alignment", "w:leader"])),
        (CLEARED, Attrs(&["w:clear"])),
    ],
    #[rustfmt::skip]
    order: &[
        "w:rStyle", "w:rFonts", "w:b", "w:bCs", "w:i", "w:iCs", "w:caps", "w:smallCaps", "w:strike", "w:dstrike", "w:outline", "w:shadow", "w:emboss", "w:imprint",
        "w:noProof", "w:snapToGrid", "w:vanish", "w:webHidden", "w:color", "w:spacing", "w:w", "w:kern", "w:position", "w:sz", "w:szCs", "w:highlight", "w:u", "w:effect",
        "w:bdr", "w:shd", "w:fitText", "w:vertAlign", "w:rtl", "w:cs", "w:em", "w:lang", "w:eastAsianLayout", "w:specVanish",
        "w14:glow", "w14:shadow", "w14:reflection", "w14:textOutline", "w14:textFill", "w14:scene3d", "w14:props3d", "w14:ligatures", "w14:numForm", "w14:numSpacing", "w14:stylisticSets", "w14:cntxtAlts",
    ],
};
pub static PARAGRAPH: Place = Place {
    rows: &[
        ("w:pBdr", Inside),
        ("w:shd", Whole),
        ("w:tabs", Inside),
        ("w:kinsoku", Whole),
        ("w:wordWrap", Whole),
        ("w:overflowPunct", Whole),
        ("w:topLinePunct", Whole),
        ("w:autoSpaceDE", Whole),
        ("w:autoSpaceDN", Whole),
        ("w:adjustRightInd", Whole),
        ("w:spacing", Attrs(&["w:beforeLines", "w:beforeAutospacing", "w:afterLines", "w:afterAutospacing"])),
        ("w:ind", Attrs(&["w:startChars", "w:leftChars", "w:endChars", "w:rightChars", "w:firstLineChars", "w:hangingChars"])),
        ("w:mirrorIndents", Whole),
        ("w:suppressOverlap", Whole),
        ("w:jc", Attrs(&["w:val"])),
        ("w:textDirection", Whole),
        ("w:textAlignment", Whole),
        ("w:textboxTightWrap", Whole),
        ("w:divId", Whole),
        ("w15:collapsed", Whole),
    ],
    #[rustfmt::skip]
    order: &[
        "w:pStyle", "w:keepNext", "w:keepLines", "w:pageBreakBefore", "w:framePr", "w:widowControl", "w:numPr", "w:suppressLineNumbers", "w:pBdr", "w:shd", "w:tabs",
        "w:suppressAutoHyphens", "w:kinsoku", "w:wordWrap", "w:overflowPunct", "w:topLinePunct", "w:autoSpaceDE", "w:autoSpaceDN", "w:bidi", "w:adjustRightInd", "w:snapToGrid",
        "w:spacing", "w:ind", "w:contextualSpacing", "w:mirrorIndents", "w:suppressOverlap", "w:jc", "w:textDirection", "w:textAlignment", "w:textboxTightWrap", "w:outlineLvl",
        "w:divId", "w15:collapsed", "w:rPr", "w:sectPr", "w:pPrChange",
    ],
};
pub static CELL: Place = Place {
    rows: &[("w:tcBorders", Inside), ("w:shd", Whole), ("w:noWrap", Whole), ("w:tcFitText", Whole), ("w:hideMark", Whole)],
    #[rustfmt::skip]
    order: &["w:cnfStyle", "w:tcW", "w:gridSpan", "w:hMerge", "w:vMerge", "w:tcBorders", "w:shd", "w:noWrap", "w:tcMar", "w:textDirection", "w:tcFitText", "w:vAlign", "w:hideMark", "w:cellIns", "w:cellDel"],
};
pub static ROW: Place = Place {
    rows: &[("w:divId", Whole), ("w:gridBefore", Whole), ("w:wBefore", Whole), ("w:hidden", Whole), ("w:tblCellSpacing", Whole), ("w:jc", Whole)],
    order: &["w:cnfStyle", "w:divId", "w:gridBefore", "w:gridAfter", "w:wBefore", "w:wAfter", "w:cantSplit", "w:trHeight", "w:tblHeader", "w:tblCellSpacing", "w:jc", "w:hidden", "w:ins", "w:del"],
};
pub static TABLE: Place = Place {
    rows: &[("w:shd", Whole), ("w:tblLayout", Whole), ("w:tblLook", Whole)],
    #[rustfmt::skip]
    order: &["w:tblStyle", "w:tblpPr", "w:tblOverlap", "w:bidiVisual", "w:tblStyleRowBandSize", "w:tblStyleColBandSize", "w:tblW", "w:jc", "w:tblCellSpacing", "w:tblInd", "w:tblBorders", "w:shd", "w:tblLayout", "w:tblCellMar", "w:tblLook", "w:tblCaption", "w:tblDescription"],
};
pub static SECTION: Place = Place {
    rows: &[
        ("w:paperSrc", Whole),
        ("w:pgBorders", Whole),
        ("w:lnNumType", Attrs(&["w:start", "w:restart"])),
        ("w:pgNumType", Attrs(&["w:fmt", "w:chapStyle", "w:chapSep"])),
        ("w:formProt", Whole),
        ("w:vAlign", Whole),
        ("w:noEndnote", Whole),
        ("w:textDirection", Whole),
        ("w:rtlGutter", Whole),
        ("w:docGrid", Attrs(&["w:type", "w:charSpace"])),
    ],
    #[rustfmt::skip]
    order: &[
        "w:headerReference", "w:footerReference", "w:footnotePr", "w:endnotePr", "w:type", "w:pgSz", "w:pgMar", "w:paperSrc", "w:pgBorders", "w:lnNumType", "w:pgNumType", "w:cols", "w:formProt", "w:vAlign",
        "w:noEndnote", "w:titlePg", "w:textDirection", "w:bidi", "w:rtlGutter", "w:docGrid", "w:printerSettings",
    ],
};
pub static LEVEL: Place = Place {
    rows: &[("w:numFmt", Attrs(&["w:val"])), ("w:lvlRestart", Whole), ("w:isLgl", Whole)],
    order: &["w:start", "w:numFmt", "w:lvlRestart", "w:pStyle", "w:isLgl", "w:suff", "w:lvlText", "w:lvlPicBulletId", "w:legacy", "w:lvlJc", "w:pPr", "w:rPr"],
};
pub static STYLE: Place = Place {
    rows: &[("w:aliases", Whole), ("w:autoRedefine", Whole), ("w:hidden", Whole), ("w:uiPriority", Whole), ("w:semiHidden", Whole), ("w:unhideWhenUsed", Whole), ("w:locked", Whole)],
    #[rustfmt::skip]
    order: &["w:name", "w:aliases", "w:basedOn", "w:next", "w:link", "w:autoRedefine", "w:hidden", "w:uiPriority", "w:semiHidden", "w:unhideWhenUsed", "w:qFormat", "w:locked", "w:personal", "w:rsid", "w:pPr", "w:rPr"],
};
pub static SETTINGS: Place = Place {
    #[rustfmt::skip]
    rows: &[
        ("w:writeProtection", Whole), ("w:view", Whole), ("w:zoom", Whole), ("w:removePersonalInformation", Whole), ("w:removeDateAndTime", Whole), ("w:doNotDisplayPageBoundaries", Whole),
        ("w:printFractionalCharacterWidth", Whole), ("w:printFormsData", Whole), ("w:embedSystemFonts", Whole), ("w:saveSubsetFonts", Whole), ("w:saveFormsData", Whole),
        ("w:alignBordersAndEdges", Whole), ("w:bordersDoNotSurroundHeader", Whole), ("w:bordersDoNotSurroundFooter", Whole), ("w:gutterAtTop", Whole), ("w:hideSpellingErrors", Whole), ("w:hideGrammaticalErrors", Whole),
        ("w:documentType", Whole), ("w:revisionView", Whole), ("w:doNotTrackMoves", Whole), ("w:doNotTrackFormatting", Whole), ("w:autoFormatOverride", Whole), ("w:styleLockTheme", Whole), ("w:styleLockQFSet", Whole),
        ("w:bookFoldRevPrinting", Whole), ("w:bookFoldPrinting", Whole), ("w:bookFoldPrintingSheets", Whole), ("w:drawingGridHorizontalSpacing", Whole), ("w:drawingGridVerticalSpacing", Whole),
        ("w:displayHorizontalDrawingGridEvery", Whole), ("w:displayVerticalDrawingGridEvery", Whole), ("w:doNotShadeFormData", Whole), ("w:noPunctuationKerning", Whole), ("w:characterSpacingControl", Whole),
        ("w:printTwoOnOne", Whole), ("w:strictFirstAndLastChars", Whole), ("w:noLineBreaksAfter", Whole), ("w:noLineBreaksBefore", Whole), ("w:alwaysShowPlaceholderText", Whole), ("w:updateFields", Whole),
        ("w:themeFontLang", Whole), ("w:doNotAutoCompressPictures", Whole), ("w:decimalSymbol", Whole), ("w:listSeparator", Whole),
    ],
    #[rustfmt::skip]
    order: &[
        "w:writeProtection", "w:view", "w:zoom", "w:removePersonalInformation", "w:removeDateAndTime", "w:doNotDisplayPageBoundaries", "w:displayBackgroundShape", "w:printFractionalCharacterWidth", "w:printFormsData",
        "w:embedTrueTypeFonts", "w:embedSystemFonts", "w:saveSubsetFonts", "w:saveFormsData", "w:mirrorMargins", "w:alignBordersAndEdges", "w:bordersDoNotSurroundHeader", "w:bordersDoNotSurroundFooter", "w:gutterAtTop",
        "w:hideSpellingErrors", "w:hideGrammaticalErrors", "w:documentType", "w:mailMerge", "w:revisionView", "w:trackRevisions", "w:doNotTrackMoves", "w:doNotTrackFormatting", "w:documentProtection",
        "w:autoFormatOverride", "w:styleLockTheme", "w:styleLockQFSet", "w:defaultTabStop", "w:autoHyphenation", "w:consecutiveHyphenLimit", "w:hyphenationZone", "w:doNotHyphenateCaps", "w:evenAndOddHeaders",
        "w:bookFoldRevPrinting", "w:bookFoldPrinting", "w:bookFoldPrintingSheets", "w:drawingGridHorizontalSpacing", "w:drawingGridVerticalSpacing", "w:displayHorizontalDrawingGridEvery",
        "w:displayVerticalDrawingGridEvery", "w:doNotShadeFormData", "w:noPunctuationKerning", "w:characterSpacingControl", "w:printTwoOnOne", "w:strictFirstAndLastChars", "w:noLineBreaksAfter", "w:noLineBreaksBefore",
        "w:alwaysShowPlaceholderText", "w:updateFields", "w:footnotePr", "w:endnotePr", "w:compat", "w:docVars", "w:themeFontLang", "w:doNotAutoCompressPictures", "w:decimalSymbol", "w:listSeparator",
    ],
};

/// The longest element that is kept, and all of them of one place.
const MAX_ONE: usize = 4000;
const MAX_ALL: usize = 16_000;
const MAX_VALUE: usize = 400;
const MAX_DEPTH: usize = 6;
const W14: &str = " xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"";
const W15: &str = " xmlns:w15=\"http://schemas.microsoft.com/office/word/2012/wordml\"";

fn on(x: &E) -> bool {
    !matches!(x.attr("w:val"), Some("0" | "false" | "off"))
}
/// Whether the model has not this already.
fn wanted(place: &Place, x: &E) -> bool {
    let val = x.attr("w:val");
    match x.n.as_str() {
        "w:shd" => !matches!(val, None | Some("clear" | "nil" | "solid")),
        // With signs that are not those that everybody uses.
        "w14:checkbox" => [("w14:checkedState", "2612"), ("w14:uncheckedState", "2610")].iter().any(|(n, usual)| x.child(n).is_some_and(|s| s.attr("w14:val") != Some(usual))),
        "w14:textFill" => x.child("w14:solidFill").is_none(),
        "w14:textOutline" => x.elems().any(|f| !f.is("w14:noFill")),
        "w:jc" => val.is_some_and(|v| v.ends_with("Kashida") || !std::ptr::eq(place, &PARAGRAPH)),
        "w:numFmt" => val.is_some_and(super::unsaid::in_figures) && x.attr("w:format").is_none(),
        "w:tblLayout" => x.attr("w:type") == Some("autofit"),
        // The parts of the table style in use, where they are not those of a new table.
        "w:tblLook" => {
            let bits = val.and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(0);
            [("w:firstRow", 0x20, true), ("w:lastRow", 0x40, false), ("w:firstColumn", 0x80, true), ("w:lastColumn", 0x100, false), ("w:noHBand", 0x200, false), ("w:noVBand", 0x400, true)]
                .iter()
                .any(|(n, bit, usual)| x.attr(n).map_or(bits & bit != 0, |v| matches!(v, "1" | "true" | "on")) != *usual)
        }
        "w:vAlign" => val.is_some_and(|v| v != "top"),
        "w:formProt" => !on(x),
        "w:pgBorders" => {
            let art = |b: &E| b.attr("w:val").is_some_and(|v| super::borders::is_art(v));
            matches!(x.attr("w:display"), Some("firstPage" | "notFirstPage")) || x.attr("w:zOrder") == Some("back") || x.elems().any(art)
        }
        _ => true,
    }
}
/// Which of the attributes of an element that is there for others.
fn attr_wanted(x: &E, n: &str, v: &str) -> bool {
    match (x.n.as_str(), n) {
        ("w:pgNumType", "w:fmt") => super::unsaid::in_figures(v),
        ("w:docGrid", "w:type") => matches!(v, "linesAndChars" | "snapToChars"),
        ("w:lnNumType", "w:start") => v != "0",
        ("w:lnNumType", _) => v == "newSection",
        _ => true,
    }
}
fn child_wanted(x: &E) -> bool {
    match x.n.as_str() {
        "w:tab" => x.attr("w:val") == Some("bar") || x.attr("w:leader") == Some("heavy"),
        "w:bar" | "w:tl2br" | "w:tr2bl" => true,
        _ => false,
    }
}
fn own(n: &str) -> bool {
    let plain = |r: &str| !r.is_empty() && r.bytes().all(|b| b.is_ascii_alphanumeric());
    n != "xmlns" && plain(n) || ["w:", "w14:", "w15:", "ro:"].iter().any(|p| n.strip_prefix(p).is_some_and(plain))
}
fn attributes<'e>(o: &mut String, a: impl Iterator<Item = &'e (String, String)>) {
    // A damaged file may say one twice, and what is written has to open.
    let mut said = std::collections::HashSet::new();
    for (n, v) in a.filter(|(n, v)| own(n) && v.len() <= MAX_VALUE).take(40).filter(|(n, _)| said.insert(n.as_str())) {
        let _ = write!(o, " {n}=\"{}\"", xml_escape(v));
    }
}
/// The element with all that it has inside; false if it is too much.
fn copy(x: &E, deep: usize, o: &mut String) -> bool {
    if !own(&x.n) || deep > MAX_DEPTH || o.len() > MAX_ONE {
        return false;
    }
    let _ = write!(o, "<{}", x.n);
    attributes(o, x.a.iter());
    if x.elems().next().is_none() {
        o.push_str("/>");
        return o.len() <= MAX_ONE;
    }
    o.push('>');
    if !x.elems().filter(|c| own(&c.n)).all(|c| copy(c, deep + 1, o)) {
        return false;
    }
    let _ = write!(o, "</{}>", x.n);
    o.len() <= MAX_ONE
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Bit {
    n: &'static str,
    pub xml: String,
}
/// What of a place of a DOCX goes with an ODT.
#[derive(Clone, Debug, Default)]
pub struct WordKept(Option<Arc<[Bit]>>);
impl PartialEq for WordKept {
    fn eq(&self, o: &WordKept) -> bool {
        match (&self.0, &o.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

/// The elements one after another, without what they have inside.
pub(crate) fn pieces(s: &str) -> Vec<&str> {
    let mut v = vec![];
    let (mut from, mut at, mut deep) = (0, 0, 0usize);
    while let Some(i) = s[at..].find('<').map(|i| at + i) {
        let mut quoted = false;
        let Some(end) = s[i..].bytes().position(|b| {
            quoted ^= b == b'"';
            b == b'>' && !quoted
        }) else {
            break;
        };
        let end = i + end + 1;
        if s[i..].starts_with("</") {
            deep = deep.saturating_sub(1);
        } else if !s[i..end].ends_with("/>") {
            deep += 1;
        }
        at = end;
        if deep == 0 {
            v.push(&s[from..end]);
            from = end;
        }
    }
    if from < s.len() {
        v.push(&s[from..]);
    }
    v
}
pub(crate) fn name(piece: &str) -> &str {
    piece.trim_start_matches('<').split([' ', '/', '>']).next().unwrap_or("")
}
/// Where the opening tag of a piece ends, before its `/>` or its `>`.
pub(crate) fn tag_end(piece: &str) -> usize {
    let mut quoted = false;
    let end = piece.bytes().position(|b| {
        quoted ^= b == b'"';
        b == b'>' && !quoted
    });
    let end = end.unwrap_or(piece.len());
    if piece[..end].ends_with('/') { end - 1 } else { end }
}
fn value<'a>(tag: &'a str, n: &str) -> Option<(usize, &'a str)> {
    let i = tag.find(&format!(" {n}=\""))?;
    let from = i + n.len() + 3;
    Some((from, &tag[from..from + tag[from..].find('"')?]))
}
/// The tag of a piece with the attributes of another one.
fn overlay(piece: &str, more: &str) -> String {
    let mut o = piece.to_string();
    for (n, v) in super::kept::written(more[..tag_end(more)].split_once(' ').map_or("", |x| x.1)) {
        let v = xml_escape(&v);
        let end = tag_end(&o);
        match value(&o[..end], n).map(|(i, w)| i..i + w.len()) {
            Some(r) => o.replace_range(r, &v),
            None => o.insert_str(end, &format!(" {n}=\"{v}\"")),
        }
    }
    o
}
pub(crate) fn content(piece: &str) -> &str {
    let from = (tag_end(piece) + 1).min(piece.len());
    piece[from..].rfind("</").map_or("", |to| &piece[from..from + to])
}
/// The children of both: one that is in the same place goes instead of the other.
fn join(piece: &str, more: &str) -> String {
    let of = |x: &str| value(&x[..tag_end(x)], "w:pos").map(|v| v.1.to_string());
    let new = pieces(content(more));
    let mut o: Vec<&str> = pieces(content(piece));
    for x in new {
        match of(x).and_then(|p| o.iter().position(|y| of(y).as_ref() == Some(&p))) {
            Some(i) => o[i] = x,
            None => o.push(x),
        }
    }
    let end = tag_end(piece);
    format!("{}>{}</{}>", &piece[..end], o.concat(), name(piece))
}

/// The same on what is written from there on.
pub fn put_from(w: &WordKept, place: &Place, start: usize, o: &mut String) {
    if !w.is_empty() {
        let mut own = o.split_off(start);
        w.put(place, &mut own);
        o.push_str(&own);
    }
}

impl WordKept {
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }
    fn of(v: Vec<Bit>) -> WordKept {
        WordKept(Some(v).filter(|v| !v.is_empty()).and_then(allowance::share))
    }
    /// Of `w:rPr`, `w:pPr`…
    pub fn from_word(place: &Place, e: &E) -> WordKept {
        let mut v: Vec<Bit> = vec![];
        let mut all = 0;
        for x in e.elems() {
            let Some((n, how)) = place.rows.iter().find(|r| r.0 == x.n) else { continue };
            if !wanted(place, x) || v.iter().any(|b| b.n == *n) {
                continue;
            }
            let mut xml = String::new();
            let fits = match how {
                Whole => copy(x, 0, &mut xml),
                Inside => {
                    let some = E { n: x.n.clone(), a: vec![], h: x.elems().filter(|c| child_wanted(c)).map(|c| H::E(c.clone())).collect() };
                    !some.h.is_empty() && copy(&some, 0, &mut xml)
                }
                Attrs(k) => {
                    let _ = write!(xml, "<{n}");
                    let bare = xml.len();
                    attributes(&mut xml, x.a.iter().filter(|(a, v)| k.contains(&a.as_str()) && attr_wanted(x, a, v)));
                    let any = xml.len() > bare;
                    xml.push_str("/>");
                    any
                }
            };
            all += xml.len();
            if fits && all <= MAX_ALL {
                v.push(Bit { n, xml });
            }
        }
        WordKept::of(v)
    }
    /// Of the attribute of an ODT.
    pub fn from_odf(place: &Place, e: &E) -> WordKept {
        e.attr("ro:word").map(|s| WordKept::parse(place, s)).unwrap_or_default()
    }
    pub fn parse(place: &Place, s: &str) -> WordKept {
        if s.len() > MAX_ALL {
            return WordKept(None);
        }
        let whole = format!("<x xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"{W14}{W15}>{s}</x>");
        super::dom::read(whole.as_bytes()).map(|x| WordKept::from_word(place, &x)).unwrap_or_default()
    }
    /// All of it, as it was.
    pub fn xml(&self) -> String {
        self.0.iter().flat_map(|v| v.iter()).map(|b| b.xml.as_str()).collect()
    }
    /// The attribute of an ODT.
    pub fn attr(&self) -> String {
        if self.is_empty() { String::new() } else { format!(" ro:word=\"{}\"", xml_escape(&self.xml())) }
    }
    /// The attribute with only one of its elements, and that one as it is.
    pub fn attr_of(&self, n: &str) -> String {
        self.one(n).map(|x| format!(" ro:word=\"{}\"", xml_escape(x))).unwrap_or_default()
    }
    pub fn one(&self, n: &str) -> Option<&str> {
        self.0.as_ref()?.iter().find(|b| b.n == n).map(|b| b.xml.as_str())
    }
    /// Adds an element that is there with another name.
    pub fn add_like(&mut self, place: &Place, n: &str, x: &E) {
        let one = E { n: n.into(), a: x.a.clone(), h: vec![] };
        self.over(&WordKept::from_word(place, &E { h: vec![H::E(one)], ..Default::default() }));
    }
    pub fn has(&self, n: &str) -> bool {
        self.0.iter().flat_map(|v| v.iter()).any(|b| b.n == n)
    }
    /// An attribute of one of its elements, if it is there: `w:val` of what only is, is `1`.
    pub fn get(&self, n: &str, k: &str) -> Option<&str> {
        let b = self.0.as_ref()?.iter().find(|b| b.n == n)?;
        value(&b.xml[..tag_end(&b.xml)], k).map(|v| v.1).or((k == "w:val").then_some("1"))
    }
    pub fn off(&self, n: &str) -> bool {
        matches!(self.get(n, "w:val"), Some("0" | "false" | "off"))
    }
    pub fn on(&self, n: &str) -> bool {
        self.has(n) && !self.off(n)
    }
    /// The attributes of one of the elements inside one of these.
    pub fn child(&self, n: &str, child: &str) -> Option<E> {
        let b = self.0.as_ref()?.iter().find(|b| b.n == n)?;
        let x = pieces(content(&b.xml)).into_iter().find(|x| name(x) == child)?;
        let a = super::kept::written(x[..tag_end(x)].split_once(' ')?.1).map(|(n, v)| (n.to_string(), v)).collect();
        Some(E { n: child.into(), a, h: vec![] })
    }
    pub fn without(&mut self, n: &str) {
        if self.has(n) {
            *self = WordKept::of(self.0.iter().flat_map(|v| v.iter()).filter(|b| b.n != n).cloned().collect());
        }
    }
    /// Adds an element that something of the ODT stands for, if it is not already there.
    pub fn add(&mut self, place: &Place, xml: &str) {
        let new = WordKept::parse(place, xml);
        let now: Vec<Bit> = new.0.iter().flat_map(|v| v.iter()).filter(|b| !self.has(b.n)).cloned().collect();
        if !now.is_empty() {
            *self = WordKept::of(self.0.iter().flat_map(|v| v.iter()).cloned().chain(now).collect());
        }
    }
    /// Overlays another one.
    pub fn over(&mut self, o: &WordKept) {
        if o.is_empty() || self == o {
            return;
        }
        if self.is_empty() {
            self.0.clone_from(&o.0);
            return;
        }
        if let (Some(a), Some(b)) = (&self.0, &o.0) {
            self.0 = allowance::both(a, b, || WordKept::laid(self, o).0);
        }
    }
    fn laid(under: &WordKept, o: &WordKept) -> WordKept {
        let mut v: Vec<Bit> = under.0.iter().flat_map(|v| v.iter()).cloned().collect();
        for b in o.0.iter().flat_map(|v| v.iter()) {
            match v.iter_mut().find(|x| x.n == b.n) {
                // Only attributes: those that both say are of the one above.
                Some(x) if content(&x.xml).is_empty() && content(&b.xml).is_empty() => x.xml = overlay(&x.xml, &b.xml),
                Some(x) => x.xml.clone_from(&b.xml),
                None => v.push(b.clone()),
            }
        }
        WordKept::of(v)
    }
    /// Puts it among the elements that are written, where Word wants each one.
    pub fn put(&self, place: &Place, o: &mut String) {
        let Some(bits) = self.0.as_ref().filter(|b| allowance::write(b.iter().map(|b| b.xml.len()).sum())) else { return };
        let mut now: Vec<String> = pieces(o).into_iter().map(String::from).collect();
        for b in bits.iter().filter(|b| !b.n.starts_with("ro:")) {
            let how = place.rows.iter().find(|r| r.0 == b.n).map_or(Whole, |r| r.1);
            let mut xml = b.xml.clone();
            for (p, space) in [("<w14:", W14), ("<w15:", W15)] {
                if xml.starts_with(p) {
                    xml.insert_str(tag_end(&xml), space);
                }
            }
            if let Some(p) = now.iter_mut().find(|p| name(p) == b.n) {
                *p = match how {
                    Whole => xml,
                    Inside => join(p, &xml),
                    Attrs(_) => overlay(p, &xml),
                };
                continue;
            }
            // How the lines are numbered is of the whole document: where they are not, it is of nothing.
            if b.n == "w:lnNumType" {
                continue;
            }
            let at = |n: &str| place.order.iter().position(|x| *x == n);
            let k = at(b.n).unwrap_or(usize::MAX);
            let i = now.iter().position(|p| at(name(p)).is_some_and(|x| x > k)).unwrap_or(now.len());
            now.insert(i, xml);
        }
        *o = now.concat();
    }
}

// ---------- What ODF does have for some of it ----------

/// Of a style, that LibreOffice has too.
pub const STYLE_MARKS: [(&str, &str); 2] = [("w:autoRedefine", "style:auto-update"), ("w:semiHidden", "style:hidden")];
pub fn style_from_odf(e: &E) -> WordKept {
    let mut w = WordKept::from_odf(&STYLE, e);
    for (n, k) in STYLE_MARKS {
        if e.attr(k) == Some("true") {
            w.add(&STYLE, &format!("<{n}/>"));
        }
    }
    w
}

/// Of a control: what LibreOffice has too.
const CONTROLS: [(&str, &str, &str); 5] = [
    ("w15:color", "w:val", "loext:color"),
    ("w15:appearance", "w15:val", "loext:appearance"),
    ("w:dataBinding", "w:prefixMappings", "loext:data-binding-prefix-mappings"),
    ("w:dataBinding", "w:xpath", "loext:data-binding-xpath"),
    ("w:dataBinding", "w:storeItemID", "loext:data-binding-store-item-id"),
];
pub fn control_to_odf(w: &WordKept, o: &mut String) {
    for (n, k, odf) in CONTROLS {
        // It is already escaped.
        if let Some(v) = w.get(n, k).filter(|v| !v.is_empty()) {
            let _ = write!(o, " {odf}=\"{v}\"");
        }
    }
    o.push_str(&w.attr());
}
pub fn control_from_odf(x: &E) -> WordKept {
    let mut w = WordKept::from_odf(&CONTROL, x);
    for n in ["w15:color", "w15:appearance", "w:dataBinding"] {
        let a: String = CONTROLS.iter().filter(|c| c.0 == n).filter_map(|(_, k, odf)| Some(format!(" {k}=\"{}\"", xml_escape(x.attr(odf)?)))).collect();
        if !a.is_empty() {
            w.add(&CONTROL, &format!("<{n}{a}/>"));
        }
    }
    w
}

/// Longest title of a frame.
const MAX_TITLE: usize = 100;
/// Of a `wp:anchor` or a `wp:inline`, with its `a:graphicData`.
pub fn frame_from_word(frame: &E, data: &E) -> WordKept {
    let mut a: Vec<(String, String)> = vec![];
    let mut say = |k: &str, v: &str| a.push((k.into(), v.into()));
    if frame.is("wp:anchor") {
        for (k, usual) in [("locked", false), ("layoutInCell", true), ("allowOverlap", true)] {
            let v = frame.attr(k).map_or(usual, |v| !matches!(v, "0" | "false" | "off"));
            if v != usual {
                say(k, if v { "1" } else { "0" });
            }
        }
        // In parts of something, there or in the choice of those that know it.
        let find = |k: &str, child: &str| {
            let choices = frame.children("mc:AlternateContent").filter_map(|c| c.child("mc:Choice")?.child(k));
            let v = frame.child(k).into_iter().chain(choices).find_map(|p| Some((p.attr("relativeFrom")?, p.child(child)?.text().trim().parse::<i32>().ok()?)));
            v.filter(|v| v.1 != 0 && v.0.len() < 40)
        };
        for (k, n, child) in [("posh", "wp:positionH", "wp14:pctPosHOffset"), ("posv", "wp:positionV", "wp14:pctPosVOffset"), ("relw", "wp14:sizeRelH", "wp14:pctWidth"), ("relh", "wp14:sizeRelV", "wp14:pctHeight")] {
            if let Some((of, n)) = find(n, child) {
                say(k, &format!("{of} {n}"));
            }
        }
        for (k, n) in [("halign", "wp:positionH"), ("valign", "wp:positionV")] {
            if let Some(v) = frame.path(&[n, "wp:align"]).map(|x| x.text()).filter(|v| matches!(v.trim(), "inside" | "outside")) {
                say(k, v.trim());
            }
        }
    }
    if let Some(p) = frame.child("wp:docPr") {
        if let Some(t) = p.attr("title").filter(|t| !t.is_empty()) {
            say("title", &t.chars().take(MAX_TITLE).collect::<String>());
        }
        if matches!(p.attr("hidden"), Some("1" | "true")) {
            say("hidden", "1");
        }
        let exts = p.elems().flat_map(|l| l.elems()).flat_map(|e| e.elems());
        if exts.filter(|d| d.n.ends_with(":decorative")).any(|d| !matches!(d.attr("val"), Some("0" | "false"))) {
            say("decorative", "1");
        }
    }
    let locks = [frame.path(&["wp:cNvGraphicFramePr", "a:graphicFrameLocks"]), data.path(&["pic:pic", "pic:nvPicPr", "pic:cNvPicPr", "a:picLocks"])];
    let on: Vec<&str> = LOCKS.iter().filter(|l| locks.iter().flatten().any(|e| matches!(e.attr(l), Some("1" | "true")))).copied().collect();
    if !on.is_empty() {
        say("locks", &on.join(" "));
    }
    // Of a text box, how its text is in it, and what line it has around.
    if let Some(b) = data.path(&["wps:wsp", "wps:bodyPr"]) {
        for (k, usual) in OF_BOX {
            if let Some(v) = b.attr(k).filter(|v| *v != usual && is_word(v)) {
                say(k, v);
            }
        }
    }
    if let Some(v) = data.path(&["wps:wsp", "wps:spPr", "a:ln"]).and_then(|l| l.attr("cmpd")).filter(|v| *v != "sng" && is_word(v)) {
        say("cmpd", v);
    }
    if a.is_empty() {
        return WordKept(None);
    }
    WordKept::from_word(&FRAME, &E { h: vec![H::E(E { n: FRAMED.into(), a, h: vec![] })], ..Default::default() })
}
/// Of the text of a box, and what it is when it is not said.
const OF_BOX: [(&str, &str); 6] = [("wrap", "square"), ("numCol", "1"), ("spcCol", "0"), ("vertOverflow", "overflow"), ("horzOverflow", "overflow"), ("upright", "0")];
fn is_word(v: &str) -> bool {
    (1..=12).contains(&v.len()) && v.bytes().all(|c| c.is_ascii_alphanumeric())
}
/// The same in the graphic of a DOCX, where it does not say another thing.
pub fn box_to_word(w: &WordKept, mut g: String) -> String {
    if w.is_empty() || !g.contains("<wps:wsp>") {
        return g;
    }
    let set = |g: &mut String, tag: &str, k: &str| {
        let Some(v) = w.get(FRAMED, k).filter(|v| is_word(v)) else { return };
        let Some(at) = g.find("</wps:spPr>").and_then(|end| if tag == "<a:ln" { g[..end].rfind(tag) } else { g.rfind(tag) }) else { return };
        // Not `a:lnTo`, of a shape without a line.
        if !g[at + tag.len()..].starts_with([' ', '>', '/']) {
            return;
        }
        let end = tag_end(&g[at..]);
        if value(&g[at..at + end], k).is_none() {
            g.insert_str(at + tag.len(), &format!(" {k}=\"{v}\""));
        }
    };
    OF_BOX.iter().for_each(|(k, _)| set(&mut g, "<wps:bodyPr", k));
    // Not a line that is not there.
    if !g.contains("<a:ln><a:noFill/>") {
        set(&mut g, "<a:ln", "cmpd");
    }
    g
}
#[cfg(test)]
pub fn framed_for_test(said: &str) -> WordKept {
    WordKept::parse(&FRAME, &format!("<{FRAMED} {said}/>"))
}
/// In the style of a frame, after what the ODT said of it.
pub fn frame_look_to_odf(w: &WordKept, o: &mut String) {
    let say = |k: &str| w.get(FRAMED, k);
    for (k, n, v) in [("allowOverlap", "loext:allow-overlap", "false"), ("layoutInCell", "style:flow-with-text", "false"), ("decorative", "loext:decorative", "true")] {
        if say(k).is_some() && !o.contains(n) {
            let _ = write!(o, " {n}=\"{v}\"");
        }
    }
    for (k, n) in [("relw", "width"), ("relh", "height")] {
        if say(k).is_some_and(|v| v.starts_with("page ")) && !o.contains(&format!("loext:rel-{n}-rel")) {
            let _ = write!(o, " loext:rel-{n}-rel=\"page\"");
        }
    }
    if let Some(v) = say("halign").filter(|v| matches!(*v, "inside" | "outside")) {
        for side in ["left", "right"] {
            *o = o.replacen(&format!("style:horizontal-pos=\"{side}\""), &format!("style:horizontal-pos=\"{v}\""), 1);
        }
    }
}
/// Something that is there and is not seen.
pub fn is_hidden(w: &WordKept) -> bool {
    matches!(w.get(FRAMED, "hidden"), Some("1" | "true"))
}
/// The title of a frame.
pub fn title(w: &WordKept) -> Option<String> {
    w.get(FRAMED, "title").map(|t| ooxml::xml::unescape(t.as_bytes()).into_owned())
}
/// In the frame.
pub fn frame_to_odf(w: &WordKept, o: &mut String) {
    if w.is_empty() {
        return;
    }
    let say = |k: &str| w.get(FRAMED, k);
    if let Some(t) = say("title").filter(|_| !o.contains("svg:title=")) {
        let _ = write!(o, " svg:title=\"{t}\"");
    }
    for (k, n) in [("relw", "width"), ("relh", "height")] {
        let part = say(k).and_then(|v| v.split_once(' ')).filter(|v| matches!(v.0, "page" | "margin")).and_then(|v| v.1.parse::<i32>().ok()).filter(|v| (1000..=100_000).contains(v));
        if let Some(v) = part.filter(|_| !o.contains(&format!("style:rel-{n}="))) {
            let _ = write!(o, " style:rel-{n}=\"{}%\"", v / 1000);
        }
    }
    if is_hidden(w) {
        o.push_str(" drawooo:display=\"none\"");
    }
    o.push_str(&w.attr());
}
/// `own` is the frame, and `look` what its styles say.
pub fn frame_from_odf(own: &E, look: &E) -> WordKept {
    let said = WordKept::from_odf(&FRAME, own);
    let mut a = String::new();
    let mut say = |k: &str, v: &str| {
        let _ = write!(a, " {k}=\"{}\"", xml_escape(v));
    };
    if look.attr("loext:allow-overlap") == Some("false") {
        say("allowOverlap", "0");
    }
    if look.attr("loext:decorative") == Some("true") {
        say("decorative", "1");
    }
    if own.attr("drawooo:display").or(own.attr("draw:display")) == Some("none") {
        say("hidden", "1");
    }
    if let Some(t) = own.attr("svg:title").filter(|t| !t.is_empty()) {
        say("title", &t.chars().take(MAX_TITLE).collect::<String>());
    }
    let inside = !matches!(look.attr("style:horizontal-rel"), Some("page-start-margin" | "page-end-margin"));
    if let Some(v) = look.attr("style:horizontal-pos").filter(|v| inside && matches!(*v, "inside" | "outside")) {
        say("halign", v);
    }
    for (k, n) in [("relw", "width"), ("relh", "height")] {
        let part = own.attr(&format!("style:rel-{n}")).and_then(|v| v.strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|v| (1.0..=100.).contains(v));
        if let Some(v) = part {
            let of = if look.attr(&format!("loext:rel-{n}-rel")) == Some("page") { "page" } else { "margin" };
            say(k, &format!("{of} {}", (v * 1000.).round() as i32));
        }
    }
    if a.is_empty() {
        return said;
    }
    // What the DOCX said counts more: it is more exact.
    let mut w = WordKept::parse(&FRAME, &format!("<{FRAMED}{a}/>"));
    w.over(&said);
    w
}

/// Our own item of the settings, and the one that LibreOffice has to ask for reading only.
const ITEM: &str = "WordSettings";
const READ_ONLY: &str = "LoadReadonly";
pub fn settings_to_odf(w: &WordKept) -> String {
    if w.is_empty() {
        return String::new();
    }
    let recommended = matches!(w.get("w:writeProtection", "w:recommended"), Some("1" | "true" | "on"));
    let ask = if recommended { format!("<config:config-item config:name=\"{READ_ONLY}\" config:type=\"boolean\">true</config:config-item>") } else { String::new() };
    format!("{ask}<config:config-item config:name=\"{ITEM}\" config:type=\"string\">{}</config:config-item>", xml_escape(&w.xml()))
}
pub fn settings_from_odf(item: &dyn Fn(&str) -> Option<String>) -> WordKept {
    let said = item(ITEM).filter(|s| s.len() <= 2 * MAX_ALL);
    let mut w = said.map(|s| WordKept::parse(&SETTINGS, &ooxml::xml::unescape(s.as_bytes()))).unwrap_or_default();
    if item(READ_ONLY).as_deref() == Some("true") {
        w.add(&SETTINGS, "<w:writeProtection w:recommended=\"1\"/>");
    }
    w
}

const BRACKETS: [(&str, char, char); 4] = [("round", '(', ')'), ("square", '[', ']'), ("angle", '<', '>'), ("curly", '{', '}')];

/// Of the letters.
pub fn letters_to_odf(w: &WordKept, o: &mut String) {
    if w.is_empty() {
        return;
    }
    if w.get("w:effect", "w:val").is_some_and(|v| v != "none") {
        o.push_str(" style:text-blinking=\"true\"");
    }
    if matches!(w.get("w:eastAsianLayout", "w:combine"), Some("1" | "true" | "on")) {
        o.push_str(" style:text-combine=\"lines\"");
        if let Some(b) = w.get("w:eastAsianLayout", "w:combineBrackets").and_then(|b| BRACKETS.iter().find(|x| x.0 == b)) {
            for (k, c) in [("start", b.1), ("end", b.2)] {
                let _ = write!(o, " style:text-combine-{k}-char=\"{}\"", xml_escape(c.encode_utf8(&mut [0; 4])));
            }
        }
    }
}
pub fn letters_from_odf(t: &E) -> WordKept {
    let mut w = WordKept::from_odf(&LETTERS, t);
    if t.attr("style:text-blinking") == Some("true") {
        w.add(&LETTERS, "<w:effect w:val=\"blinkBackground\"/>");
    }
    if t.attr("style:text-combine") == Some("lines") {
        let start = t.attr("style:text-combine-start-char").and_then(|c| c.chars().next());
        let around = start.and_then(|c| BRACKETS.iter().find(|b| b.1 == c)).map(|b| format!(" w:combineBrackets=\"{}\"", b.0)).unwrap_or_default();
        w.add(&LETTERS, &format!("<w:eastAsianLayout w:combine=\"1\"{around}/>"));
    }
    w
}

/// Those of a paragraph that are a yes or a no, the attribute of ODF and what it says for each.
const LINES: [(&str, &str, &str, &str); 2] = [("w:kinsoku", "style:line-break", "strict", "normal"), ("w:overflowPunct", "style:punctuation-wrap", "hanging", "simple")];
const ALIGNED: [(&str, &str); 5] = [("auto", "auto"), ("baseline", "baseline"), ("top", "top"), ("center", "middle"), ("bottom", "bottom")];

pub fn paragraph_to_odf(w: &WordKept, o: &mut String) {
    if w.is_empty() {
        return;
    }
    for (n, k, yes, no) in LINES.iter().filter(|r| w.has(r.0)) {
        let _ = write!(o, " {k}=\"{}\"", if w.on(n) { yes } else { no });
    }
    let spaced = ["w:autoSpaceDE", "w:autoSpaceDN"];
    if spaced.iter().any(|n| w.has(n)) {
        let _ = write!(o, " style:text-autospace=\"{}\"", if spaced.iter().all(|n| w.off(n)) { "none" } else { "ideograph-alpha" });
    }
    if let Some(v) = w.get("w:textAlignment", "w:val").and_then(|v| ALIGNED.iter().find(|a| a.0 == v)) {
        let _ = write!(o, " style:vertical-align=\"{}\"", v.1);
    }
}
pub fn paragraph_from_odf(p: &E) -> WordKept {
    let mut w = WordKept::from_odf(&PARAGRAPH, p);
    for (n, k, _, no) in LINES {
        if p.attr(k) == Some(no) {
            w.add(&PARAGRAPH, &format!("<{n} w:val=\"0\"/>"));
        }
    }
    if p.attr("style:text-autospace") == Some("none") {
        w.add(&PARAGRAPH, "<w:autoSpaceDE w:val=\"0\"/><w:autoSpaceDN w:val=\"0\"/>");
    }
    if let Some(v) = p.attr("style:vertical-align").and_then(|v| ALIGNED.iter().skip(1).find(|a| a.1 == v)) {
        w.add(&PARAGRAPH, &format!("<w:textAlignment w:val=\"{}\"/>", v.0));
    }
    w
}

const DIAGONALS: [(&str, &str); 2] = [("w:tl2br", "style:diagonal-tl-br"), ("w:tr2bl", "style:diagonal-bl-tr")];

pub fn cell_to_odf(w: &WordKept, o: &mut String) {
    if w.is_empty() {
        return;
    }
    for (n, k) in DIAGONALS {
        if let Some(b) = w.child("w:tcBorders", n).as_ref().and_then(super::docx_read::border_of) {
            let _ = write!(o, " {k}=\"{}\"", super::odt_write::border(&b));
        }
    }
    if w.has("w:noWrap") {
        let _ = write!(o, " fo:wrap-option=\"{}\"", if w.on("w:noWrap") { "no-wrap" } else { "wrap" });
    }
}
pub fn cell_from_odf(p: &E) -> WordKept {
    let mut w = WordKept::from_odf(&CELL, p);
    let lines: String = DIAGONALS.iter().filter_map(|(n, k)| Some(super::docx_write::border(&n[2..], Some(&super::odt_read::border(p.attr(k)?)?)))).collect();
    if !lines.is_empty() {
        w.add(&CELL, &format!("<w:tcBorders>{lines}</w:tcBorders>"));
    }
    if p.attr("fo:wrap-option") == Some("no-wrap") {
        w.add(&CELL, "<w:noWrap/>");
    }
    w
}

pub fn page_to_odf(w: &WordKept) -> &'static str {
    match w.get("w:textDirection", "w:val") {
        Some("tbRl" | "tbRlV" | "rl" | "rlV") => " style:writing-mode=\"tb-rl\"",
        Some("btLr" | "lr") => "",
        Some("tbLrV" | "lrV") => " style:writing-mode=\"tb-lr\"",
        _ => "",
    }
}
pub fn page_from_odf(p: &E) -> WordKept {
    let mut w = WordKept::from_odf(&SECTION, p);
    match p.attr("style:writing-mode") {
        Some("tb-rl") => w.add(&SECTION, "<w:textDirection w:val=\"tbRl\"/>"),
        Some("tb-lr") => w.add(&SECTION, "<w:textDirection w:val=\"tbLrV\"/>"),
        _ => {}
    }
    w
}
