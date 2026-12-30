//! What PowerPoint says and OpenDocument has no word for, carried through an ODP as it was. The other
//! way round is `extras`.
//!
//! Beside the nearest thing that ODF knows goes what the PPTX said (`ro:ppt`), and it is put back over
//! what is written there. Only what is in these tables is taken, in one direction and in the other: a
//! file can have anything written in there, and nothing that names another part goes with it.
use super::dom::xml_escape;
use crate::allowance;
use crate::text::word_kept::{content, name, pieces, tag_end};
use ooxml::xml::Node;
use std::fmt::Write as _;
use std::sync::Arc;

/// One element: which of its attributes are kept, which of its children go whole, and which are looked into.
pub(crate) struct Rule {
    pub name: &'static str,
    pub attrs: &'static [&'static str],
    pub whole: &'static [&'static str],
    pub inside: &'static [&'static Rule],
    /// It says how something is, and does not make it: without it there, there is nothing to say.
    pub there: bool,
    /// The order of its children in the file. One that is not here goes where it was.
    pub order: &'static [&'static str],
    /// What some of its attributes say when nobody says it.
    pub usual: &'static [(&'static str, &'static [&'static str])],
}
pub(crate) const NONE: Rule = Rule { name: "", attrs: &[], whole: &[], inside: &[], there: false, order: &[], usual: &[] };

const FILLS: [&str; 6] = ["a:noFill", "a:solidFill", "a:gradFill", "a:blipFill", "a:pattFill", "a:grpFill"];
/// Children of which there is only one.
const ONE_OF: [&[&str]; 11] = [
    &["a:buFontTx", "a:buFont"],
    &["a:custGeom", "a:prstGeom"],
    &FILLS,
    &["a:effectLst", "a:effectDag"],
    &["a:tile", "a:stretch"],
    &["a:prstDash", "a:custDash"],
    &["a:uLnTx", "a:uLn"],
    &["a:uFillTx", "a:uFill"],
    &["p:present", "p:browse", "p:kiosk"],
    &["p:sldAll", "p:sldRg", "p:custShow"],
    &["a:buNone", "a:buAutoNum", "a:buChar", "a:buBlip"],
];

/// What the pointer does over something: where it leads goes in `TO` until it is written (`links`).
static HOVER: Rule = Rule { name: "a:hlinkMouseOver", attrs: &[TO, "tooltip"], ..NONE };
static HOVER_SHAPE: Rule = Rule { name: "a:hlinkHover", attrs: &[TO, "tooltip"], ..NONE };
const TO: &str = "ro:to";
/// The kind of a field that only PowerPoint has, among what is said of its letters.
pub(super) const FIELD: &str = "ro:fld";

#[rustfmt::skip]
const IN_LETTERS: &[&str] = &[
    "a:ln", "a:noFill", "a:solidFill", "a:gradFill", "a:blipFill", "a:pattFill", "a:grpFill", "a:effectLst", "a:effectDag", "a:highlight", "a:uLnTx", "a:uLn", "a:uFillTx", "a:uFill",
    "a:latin", "a:ea", "a:cs", "a:sym", "a:hlinkClick", "a:hlinkMouseOver", "a:rtl", "a:extLst",
];
pub(super) static LETTERS: Rule = Rule {
    name: "a:rPr",
    attrs: &["kumimoji", "altLang", "kern", "normalizeH", FIELD],
    whole: &["a:ln", "a:noFill", "a:solidFill", "a:gradFill", "a:pattFill", "a:effectLst", "a:uLnTx", "a:uLn", "a:uFillTx", "a:uFill", "a:ea", "a:cs", "a:sym", "a:rtl"],
    inside: &[&HOVER],
    order: IN_LETTERS,
    ..NONE
};
/// Those of a fontwork, whose paint is that of its shape.
pub(super) static BARE_LETTERS: Rule = Rule { whole: &["a:ea", "a:cs", "a:sym", "a:rtl"], ..LETTERS_OF };
const LETTERS_OF: Rule = Rule { name: "a:rPr", attrs: &["kumimoji", "altLang", "kern", "normalizeH"], order: IN_LETTERS, ..NONE };

static NUMBER: Rule = Rule { name: "a:buAutoNum", attrs: &["type"], there: true, ..NONE };
pub(super) static PARAGRAPH: Rule = Rule { name: "a:pPr", attrs: &["algn", "eaLnBrk", "fontAlgn", "latinLnBrk", "hangingPunct"], inside: &[&NUMBER], ..NONE };

/// Of one with a number, whose font ODF takes from the letters.
pub(super) static NUMBERED: Rule = Rule { name: "a:pPr", attrs: &["algn", "eaLnBrk", "fontAlgn", "latinLnBrk", "hangingPunct"], whole: &["a:buFont"], inside: &[&NUMBER], ..NONE };
/// Those of a paragraph.
pub(super) fn of_paragraph(p: Option<&Node>) -> Own {
    of(if p.is_some_and(|p| p.child("buAutoNum").is_some()) { &NUMBERED } else { &PARAGRAPH }, p)
}

static HEAD: Rule = Rule { name: "a:headEnd", attrs: &["w", "len"], there: true, ..NONE };
static TAIL: Rule = Rule { name: "a:tailEnd", ..HEAD_OF };
const HEAD_OF: Rule = Rule { attrs: &["w", "len"], there: true, ..NONE };
const IN_LINE: &[&str] = &["a:noFill", "a:solidFill", "a:gradFill", "a:pattFill", "a:prstDash", "a:custDash", "a:round", "a:bevel", "a:miter", "a:headEnd", "a:tailEnd", "a:extLst"];
static LINE: Rule = Rule { name: "a:ln", attrs: &["cmpd", "algn"], whole: &["a:solidFill", "a:gradFill", "a:pattFill"], inside: &[&HEAD, &TAIL], order: IN_LINE, ..NONE };
const SIDE: Rule = Rule { attrs: &["cmpd", "algn"], whole: &["a:solidFill", "a:gradFill", "a:pattFill", "a:prstDash", "a:custDash"], there: true, order: IN_LINE, ..NONE };
static LEFT: Rule = Rule { name: "a:lnL", ..SIDE };
static RIGHT: Rule = Rule { name: "a:lnR", ..SIDE };
static TOP: Rule = Rule { name: "a:lnT", ..SIDE };
static BOTTOM: Rule = Rule { name: "a:lnB", ..SIDE };

static PATH: Rule = Rule { name: "a:path", attrs: &["path"], whole: &["a:fillToRect"], there: true, ..NONE };
static LINEAR: Rule = Rule { name: "a:lin", attrs: &["scaled"], there: true, ..NONE };
static GRADIENT: Rule = Rule { name: "a:gradFill", attrs: &["flip"], whole: &["a:tileRect"], inside: &[&PATH, &LINEAR], there: true, order: &["a:gsLst", "a:lin", "a:path", "a:tileRect"], ..NONE };
const IN_BLIP: &[&str] = &[
    "a:alphaBiLevel", "a:alphaCeiling", "a:alphaFloor", "a:alphaInv", "a:alphaMod", "a:alphaModFix", "a:alphaRepl", "a:biLevel", "a:blur", "a:clrChange", "a:clrRepl", "a:duotone", "a:fillOverlay", "a:grayscl", "a:hsl", "a:lum",
    "a:tint", "a:extLst",
];
static BLIP: Rule = Rule {
    name: "a:blip",
    whole: &["a:alphaBiLevel", "a:alphaCeiling", "a:alphaFloor", "a:alphaInv", "a:alphaRepl", "a:blur", "a:clrChange", "a:clrRepl", "a:duotone", "a:hsl", "a:tint"],
    there: true,
    order: IN_BLIP,
    ..NONE
};
const PICTURE: Rule = Rule { name: "a:blipFill", attrs: &["dpi", "rotWithShape"], whole: &["a:tile", "a:stretch"], inside: &[&BLIP], there: true, order: &["a:blip", "a:srcRect", "a:tile", "a:stretch"], ..NONE };
static FILLED: Rule = PICTURE;
/// That of a picture: what is seen of it is known.
static OF_PICTURE: Rule = Rule { name: "p:blipFill", whole: &[], ..PICTURE };

const LOCKED: Rule = Rule { attrs: &["noGrp", "noSelect", "noRot", "noEditPoints", "noAdjustHandles", "noChangeArrowheads", "noChangeShapeType", "noTextEdit", "noCrop", "noUngrp", "noDrilldown"], ..NONE };
static SHAPE_LOCKS: Rule = Rule { name: "a:spLocks", ..LOCKED };
static LINE_LOCKS: Rule = Rule { name: "a:cxnSpLocks", ..LOCKED };
static PICTURE_LOCKS: Rule = Rule { name: "a:picLocks", ..LOCKED };
static GROUP_LOCKS: Rule = Rule { name: "a:grpSpLocks", ..LOCKED };
static FRAME_LOCKS: Rule = Rule { name: "a:graphicFrameLocks", ..LOCKED };
static NAMED: Rule = Rule { name: "p:cNvPr", inside: &[&HOVER_SHAPE], there: true, order: &["a:hlinkClick", "a:hlinkHover", "a:extLst"], ..NONE };
static IS_SHAPE: Rule = Rule { name: "p:cNvSpPr", inside: &[&SHAPE_LOCKS], there: true, ..NONE };
static IS_LINE: Rule = Rule { name: "p:cNvCxnSpPr", inside: &[&LINE_LOCKS], there: true, order: &["a:cxnSpLocks", "a:stCxn", "a:endCxn"], ..NONE };
static IS_PICTURE: Rule = Rule { name: "p:cNvPicPr", attrs: &["preferRelativeResize"], inside: &[&PICTURE_LOCKS], there: true, ..NONE };
static IS_GROUP: Rule = Rule { name: "p:cNvGrpSpPr", inside: &[&GROUP_LOCKS], there: true, ..NONE };
static IS_FRAME: Rule = Rule { name: "p:cNvGraphicFramePr", inside: &[&FRAME_LOCKS], there: true, ..NONE };
static NV_SHAPE: Rule = Rule { name: "p:nvSpPr", inside: &[&NAMED, &IS_SHAPE], there: true, ..NONE };
static NV_LINE: Rule = Rule { name: "p:nvCxnSpPr", inside: &[&NAMED, &IS_LINE], there: true, ..NONE };
static NV_PICTURE: Rule = Rule { name: "p:nvPicPr", inside: &[&NAMED, &IS_PICTURE], there: true, ..NONE };
static NV_GROUP: Rule = Rule { name: "p:nvGrpSpPr", inside: &[&NAMED, &IS_GROUP], there: true, ..NONE };
static NV_FRAME: Rule = Rule { name: "p:nvGraphicFramePr", inside: &[&NAMED, &IS_FRAME], there: true, ..NONE };

#[rustfmt::skip]
const IN_SHAPE: &[&str] = &[
    "a:xfrm", "a:custGeom", "a:prstGeom", "a:noFill", "a:solidFill", "a:gradFill", "a:blipFill", "a:pattFill", "a:grpFill", "a:ln", "a:effectLst", "a:effectDag", "a:scene3d", "a:sp3d", "a:extLst",
];
static DRAWN: Rule = Rule { name: "p:spPr", attrs: &["bwMode"], whole: &["a:solidFill", "a:grpFill", "a:effectLst", "a:scene3d", "a:sp3d"], inside: &[&GRADIENT, &FILLED, &LINE], there: true, order: IN_SHAPE, ..NONE };
static DRAWN_PICTURE: Rule = Rule { whole: &["a:custGeom", "a:solidFill", "a:grpFill", "a:effectLst", "a:scene3d", "a:sp3d"], inside: &[&GRADIENT, &FILLED, &LINE], name: "p:spPr", ..DRAWN_OF };
static DRAWN_GROUP: Rule = Rule { name: "p:grpSpPr", whole: &["a:solidFill", "a:gradFill", "a:pattFill", "a:grpFill", "a:effectLst", "a:scene3d"], ..DRAWN_OF };
const DRAWN_OF: Rule = Rule { attrs: &["bwMode"], there: true, order: IN_SHAPE, ..NONE };
static BOX: Rule = Rule {
    name: "a:bodyPr",
    attrs: &["spcFirstLastPara", "vertOverflow", "horzOverflow", "rtlCol", "fromWordArt", "forceAA", "upright", "compatLnSpc"],
    whole: &["a:scene3d", "a:sp3d", "a:flatTx"],
    there: true,
    order: &["a:prstTxWarp", "a:noAutofit", "a:normAutofit", "a:spAutoFit", "a:scene3d", "a:sp3d", "a:flatTx", "a:extLst"],
    ..NONE
};
static TEXT: Rule = Rule { name: "p:txBody", inside: &[&BOX], there: true, ..NONE };
static SHAPE: Rule = Rule { name: "p:sp", whole: &["p:style"], inside: &[&NV_SHAPE, &DRAWN, &TEXT], order: &["p:nvSpPr", "p:spPr", "p:style", "p:txBody", "p:extLst"], ..NONE };
static CONNECTOR: Rule = Rule { name: "p:cxnSp", whole: &["p:style"], inside: &[&NV_LINE, &DRAWN], order: &["p:nvCxnSpPr", "p:spPr", "p:style", "p:extLst"], ..NONE };
static PHOTO: Rule = Rule { name: "p:pic", whole: &["p:style"], inside: &[&NV_PICTURE, &OF_PICTURE, &DRAWN_PICTURE], order: &["p:nvPicPr", "p:blipFill", "p:spPr", "p:style", "p:extLst"], ..NONE };
static GROUP: Rule = Rule { name: "p:grpSp", inside: &[&NV_GROUP, &DRAWN_GROUP], ..NONE };
static TABLE_SAYS: Rule = Rule { name: "a:tblPr", attrs: &["rtl"], there: true, ..NONE };
static TABLE: Rule = Rule { name: "a:tbl", inside: &[&TABLE_SAYS], there: true, ..NONE };
static DATA: Rule = Rule { name: "a:graphicData", inside: &[&TABLE], there: true, ..NONE };
static GRAPHIC: Rule = Rule { name: "a:graphic", inside: &[&DATA], there: true, ..NONE };
static FRAME: Rule = Rule { name: "p:graphicFrame", inside: &[&NV_FRAME, &GRAPHIC], ..NONE };
static OBJECTS: [&Rule; 5] = [&SHAPE, &CONNECTOR, &PHOTO, &GROUP, &FRAME];

pub(super) static CELL: Rule = Rule {
    name: "a:tcPr",
    attrs: &["anchorCtr", "horzOverflow"],
    whole: &["a:lnTlToBr", "a:lnBlToTr", "a:cell3D", "a:solidFill"],
    inside: &[&LEFT, &RIGHT, &TOP, &BOTTOM, &GRADIENT, &FILLED],
    #[rustfmt::skip]
    order: &[
        "a:lnL", "a:lnR", "a:lnT", "a:lnB", "a:lnTlToBr", "a:lnBlToTr", "a:cell3D", "a:noFill", "a:solidFill", "a:gradFill", "a:blipFill", "a:pattFill", "a:grpFill", "a:headers", "a:extLst",
    ],
    ..NONE
};
pub(super) static SLIDE: Rule = Rule { name: "p:sld", attrs: &["showMasterPhAnim"], ..NONE };
pub(super) static MASTER: Rule = Rule {
    name: "p:sldMaster",
    whole: &["p:hf"],
    order: &["p:cSld", "p:clrMap", "p:sldLayoutIdLst", "p:transition", "p:timing", "p:hf", "p:txStyles", "p:extLst"],
    ..NONE
};
pub(super) static PRESENTATION: Rule = Rule {
    name: "p:presentation",
    attrs: &["showSpecialPlsOnTitleSld", "rtl", "removePersonalInfoOnSave", "compatMode", "strictFirstAndLastChars", "autoCompressPictures", "bookmarkIdSeed"],
    whole: &["p:photoAlbum", "p:kinsoku", "p:modifyVerifier"],
    #[rustfmt::skip]
    order: &[
        "p:sldMasterIdLst", "p:notesMasterIdLst", "p:handoutMasterIdLst", "p:sldIdLst", "p:sldSz", "p:notesSz", "p:smartTags", "p:embeddedFontLst", "p:custShowLst", "p:photoAlbum", "p:custDataLst", "p:kinsoku",
        "p:defaultTextStyle", "p:modifyVerifier", "p:extLst",
    ],
    ..NONE
};
static SHOW: Rule = Rule {
    name: "p:showPr",
    whole: &["p:sldRg", "p:penClr"],
    order: &["p:present", "p:browse", "p:kiosk", "p:sldAll", "p:sldRg", "p:custShow", "p:penClr", "p:extLst"],
    ..NONE
};
pub(super) static PROPERTIES: Rule = Rule { name: "p:presentationPr", whole: &["p:prnPr", "p:clrMru"], inside: &[&SHOW], order: &["p:htmlPubPr", "p:webPr", "p:prnPr", "p:showPr", "p:clrMru", "p:extLst"], ..NONE };
pub(super) static VIEW: Rule = Rule { name: "p:viewPr", attrs: &["lastView", "showComments"], whole: &["p:gridSpacing"], ..NONE };

/// Each attribute and what it says when nobody says it, or what PowerPoint always writes.
#[rustfmt::skip]
const USUAL: [(&str, &str, &str); 27] = [
    ("a:pPr", "eaLnBrk", "1"), ("a:pPr", "latinLnBrk", "0"), ("a:pPr", "hangingPunct", "1"), ("a:pPr", "fontAlgn", "auto"), ("a:pPr", "fontAlgn", "base"),
    ("a:bodyPr", "spcFirstLastPara", "0"), ("a:bodyPr", "vertOverflow", "overflow"), ("a:bodyPr", "horzOverflow", "overflow"), ("a:bodyPr", "rtlCol", "0"), ("a:bodyPr", "fromWordArt", "0"), ("a:bodyPr", "forceAA", "0"),
    ("a:bodyPr", "compatLnSpc", "0"), ("a:bodyPr", "upright", "0"), ("a:gradFill", "flip", "none"), ("a:lin", "scaled", "0"), ("a:blipFill", "dpi", "0"), ("p:blipFill", "dpi", "0"), ("p:spPr", "bwMode", "auto"), ("a:tcPr", "anchorCtr", "0"),
    ("a:tcPr", "horzOverflow", "clip"), ("a:tblPr", "rtl", "0"), ("p:sld", "showMasterPhAnim", "1"), ("p:showPr", "showAnimation", "1"), ("p:presentation", "rtl", "0"), ("p:viewPr", "lastView", "sldView"),
    ("p:viewPr", "showComments", "1"), ("p:presentation", "saveSubsetFonts", "1"),
];
const MAX_ONE: usize = 10_000;
const MAX_ALL: usize = 16_000;
const MAX_VALUE: usize = 400;
const MAX_DEPTH: usize = 10;

fn attr_wanted(rule: &Rule, x: &Node, n: &str, v: &str) -> bool {
    match (rule.name, n) {
        ("a:pPr", "algn") => matches!(v, "dist" | "justLow" | "thaiDist"),
        ("a:buAutoNum", _) => !super::read_odp::says_number(v),
        ("a:path", _) => v == "shape",
        ("a:headEnd" | "a:tailEnd", _) => v != "med",
        ("a:ln", "cmpd") => v != "sng",
        // One of a cell can be double in ODF too.
        (_, "cmpd") => !matches!(v, "sng" | "dbl"),
        (_, "algn") => v != "ctr",
        ("a:graphicFrameLocks", "noGrp") => false,
        (l, _) if l.ends_with("Locks") => matches!(v, "1" | "true"),
        // Only one that is turned knows the difference.
        ("a:lin", "scaled") => x.num::<i64>("ang").is_some_and(|a| a % 5_400_000 != 0),
        // A paragraph may say it because its level does not.
        ("a:pPr", _) if x.is("pPr") => true,
        (r, _) => !USUAL.contains(&(r, n, v)) && !rule.usual.iter().any(|u| u.0 == n && u.1.contains(&v)),
    }
}
/// Whether the model has not this already.
fn wanted(parent: &Node, x: &Node) -> bool {
    let only = |k: &[&str]| x.children.iter().all(|c| k.contains(&&*c.name));
    let of_letters = matches!(&*parent.name, "rPr" | "defRPr" | "endParaRPr");
    match &*x.name {
        "ln" if of_letters => {
            let hollow = parent.child("noFill").is_some() && only(&["solidFill"]);
            !hollow && x.child("noFill").is_none() && !x.children.is_empty()
        }
        "noFill" => parent.child("ln").is_none_or(|l| l.child("noFill").is_some()),
        // A colour of the theme changed in a way of its own.
        "solidFill" if &*parent.name == "grpSpPr" => true,
        "solidFill" => x.child("schemeClr").is_some_and(|c| c.children.iter().any(|t| !matches!(&*t.name, "lumMod" | "lumOff" | "alpha"))),
        "effectLst" if of_letters => !x.children.is_empty() && !only(&["glow"]),
        "effectLst" => !only(&["glow", "softEdge", "reflection", "outerShdw"]) || x.child("outerShdw").is_some_and(|d| ["sx", "sy", "kx", "ky"].iter().any(|k| d.attr(k).is_some()) || d.attr("rotWithShape") != Some("0")),
        "ea" | "cs" | "sym" => x.attr("typeface").is_some_and(|f| !f.is_empty() && !f.starts_with('+') && Some(f) != parent.child("latin").and_then(|l| l.attr("typeface"))),
        "uFill" => !only(&["solidFill"]),
        "uLnTx" | "uFillTx" => parent.attr("u").is_some_and(|u| u != "none"),
        "stretch" => x.child("fillRect").is_some_and(|r| r.attributes().next().is_some()),
        // One that starts at a point is known.
        "fillToRect" => [["l", "r"], ["t", "b"]].iter().any(|k| k.iter().filter_map(|k| x.num::<i64>(k)).sum::<i64>() != 100_000),
        "tileRect" => x.attributes().next().is_some(),
        "prstDash" => x.attr("val") != Some("solid"),
        "sp3d" => !x.children.is_empty() || x.attributes().next().is_some(),
        "tabColor" => x.attr("theme").is_some(),
        // That of one cell is known.
        "selection" => x.attr("sqref").is_some_and(|r| r.contains([' ', ':'])),
        "functionGroups" => !x.children.is_empty(),
        "penClr" => !x.children.iter().all(|c| matches!((&*c.name, c.attr("val")), ("prstClr", Some("red")) | ("srgbClr", Some("FF0000" | "ff0000")))),
        _ => true,
    }
}
fn plain(n: &str) -> bool {
    !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric())
}
fn fits(v: &str) -> bool {
    v.len() <= MAX_VALUE && !v.contains(char::is_control)
}
fn write_attr(o: &mut String, n: &str, v: &str) {
    if fits(v) {
        let _ = write!(o, " {n}=\"{}\"", xml_escape(v));
    }
}
/// The element with all that it has inside; false if it is too much, or names another part.
fn copy(tag: &str, x: &Node, deep: usize, o: &mut String) -> bool {
    if deep > MAX_DEPTH || o.len() > MAX_ONE || !plain(&x.name) {
        return false;
    }
    let _ = write!(o, "<{tag}");
    for (n, v) in x.attributes().take(40) {
        // The number that Excel gives to each thing it writes says nothing.
        if n.starts_with("xmlns") || n.starts_with("xr") && n.ends_with(":uid") {
            continue;
        }
        if !plain(n) || !fits(v) {
            return false;
        }
        write_attr(o, n, v);
    }
    let inside = x.children.iter().filter(|c| !c.is("extLst"));
    if inside.clone().next().is_none() {
        o.push_str("/>");
        return o.len() <= MAX_ONE;
    }
    o.push('>');
    let of = if tag.contains(':') { "a:" } else { "" };
    if !inside.clone().all(|c| copy(&format!("{of}{}", c.name), c, deep + 1, o)) {
        return false;
    }
    let _ = write!(o, "</{tag}>");
    o.len() <= MAX_ONE
}
fn local(n: &str) -> &str {
    n.split_once(':').map_or(n, |x| x.1)
}

/// Whether that is its name, with or without what goes before the colon.
fn is(n: &str, plain: &str) -> bool {
    n.len().checked_sub(plain.len()).is_some_and(|k| n.ends_with(plain) && (k == 0 || n.as_bytes()[k - 1] == b':'))
}

/// Where a link inside one of these leads (`links`).
pub(super) type Leads<'f> = &'f mut dyn FnMut(&Node) -> Option<String>;

/// Whether it has something that `rule` may keep: almost none has.
fn has(rule: &Rule, x: &Node) -> bool {
    rule.attrs.contains(&TO)
        || x.attributes().any(|(n, v)| rule.attrs.iter().find(|k| **k == n).is_some_and(|k| attr_wanted(rule, x, k, v)))
        || x.children.iter().any(|c| match rule.inside.iter().find(|r| is(r.name, &c.name)) {
            Some(r) => has(r, c),
            None => rule.whole.iter().any(|n| is(n, &c.name)) && wanted(x, c),
        })
}
/// What `rule` keeps of an element, after `tag`; nothing if there is nothing.
fn take(rule: &Rule, tag: &str, x: &Node, leads: Leads, o: &mut String) -> bool {
    let begin = o.len();
    o.push('<');
    o.push_str(tag);
    let bare = o.len();
    for k in rule.attrs {
        if *k == TO {
            match leads(x) {
                Some(to) => write_attr(o, TO, &to),
                None => {
                    o.truncate(begin);
                    return false;
                }
            }
        } else if let Some(v) = x.attributes().find(|a| a.0 == *k).map(|a| a.1).filter(|v| attr_wanted(rule, x, k, v)) {
            write_attr(o, k, v);
        }
    }
    let said = o.len() > bare;
    o.push('>');
    let inside = o.len();
    let mut seen: Vec<&str> = vec![];
    for c in &x.children {
        if seen.contains(&&*c.name) {
            continue;
        }
        if let Some(r) = rule.inside.iter().find(|r| is(r.name, &c.name)) {
            if take(r, r.name, c, leads, o) {
                seen.push(&c.name);
            }
        } else if let Some(n) = rule.whole.iter().find(|n| is(n, &c.name)).filter(|_| wanted(x, c)) {
            let mut one = String::new();
            if copy(n, c, 0, &mut one) {
                o.push_str(&one);
                seen.push(&c.name);
            }
        }
    }
    if o.len() == inside {
        o.pop();
        o.push_str("/>");
        if !said {
            o.truncate(begin);
        }
        return said;
    }
    let _ = write!(o, "</{tag}>");
    true
}

/// What only a PPTX says of something, as it says it.
pub type Own = Option<Arc<str>>;

pub(super) fn from_pptx(rule: &Rule, x: &Node, leads: Leads) -> Own {
    if !has(rule, x) {
        return None;
    }
    let mut o = String::new();
    (take(rule, rule.name, x, leads, &mut o) && o.len() <= MAX_ALL).then(|| allowance::share(o))?
}
/// The same without links inside.
pub(crate) fn of(rule: &Rule, x: Option<&Node>) -> Own {
    from_pptx(rule, x?, &mut |_| None)
}
/// Of any object of a slide. One that is the place of a text cannot be grouped, and that is not said.
pub(super) fn of_object(x: &Node, leads: Leads) -> Own {
    let rule = OBJECTS.iter().find(|r| is(r.name, &x.name))?;
    let own = from_pptx(rule, x, leads)?;
    let place = x.children.iter().find(|c| c.name.starts_with("nv")).is_some_and(|n| n.path(&["nvPr", "ph"]).is_some());
    let own = if place { own.replace("<a:spLocks noGrp=\"1\"/>", "").replace("<a:spLocks noGrp=\"1\" ", "<a:spLocks ").replace("<p:cNvSpPr></p:cNvSpPr>", "").replace("<p:nvSpPr></p:nvSpPr>", "") } else { return Some(own) };
    (own != "<p:sp></p:sp>").then(|| allowance::share(own))?
}
fn read(s: &str) -> Option<Node> {
    if s.len() > MAX_ALL {
        return None;
    }
    let whole = format!("<x xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:ro=\"{}\">{s}</x>", super::extras::URI);
    Node::read(whole.as_bytes()).ok()?.children.into_iter().next()
}
/// Of the attribute of an ODP, which can say anything.
pub(crate) fn from_odf(rule: &'static Rule, s: Option<&str>) -> Own {
    allowance::once(rule, s?, || from_said(rule, s?))
}
fn from_said(rule: &Rule, s: &str) -> Own {
    let x = read(s)?;
    (&*x.name == local(rule.name)).then(|| from_pptx(rule, &x, &mut |h| h.attributes().find(|a| a.0 == TO).map(|a| a.1.to_string())))?
}
pub(super) fn object_from_odf(s: Option<&str>) -> Own {
    let s = s?;
    from_odf(OBJECTS.iter().find(|r| r.name == name(s))?, Some(s))
}
/// The attribute of an ODP.
pub(super) fn attr(own: &Own) -> String {
    own.as_ref().map_or(String::new(), |s| format!(" ro:ppt=\"{}\"", xml_escape(s)))
}
/// What is said here, and what is not, as it is there.
pub(super) fn join(rule: &Rule, own: &mut Own, under: &Own) {
    match (&*own, under) {
        (None, _) => own.clone_from(under),
        (Some(a), Some(b)) if !Arc::ptr_eq(a, b) && a != b => *own = allowance::both(a, b, || allowance::share(merge(b, a, rule, true, &mut |_| None))),
        _ => {}
    }
}
/// The kind of field it is, if it is one that is not known.
pub(super) fn field(own: &Own) -> Option<&str> {
    let s = own.as_ref()?;
    value(&s[..tag_end(s)], FIELD).map(|v| v.1).filter(|v| plain(v))
}
/// With the kind of a field.
pub(super) fn with_field(own: &Own, kind: Option<&str>) -> Own {
    let Some(k) = kind.filter(|k| plain(k) && k.len() <= 40) else { return own.clone() };
    let mut s = own.as_ref().map_or_else(|| "<a:rPr/>".to_string(), |s| s.to_string());
    s.insert_str(tag_end(&s), &format!(" {FIELD}=\"{k}\""));
    allowance::share(s)
}

fn value<'a>(tag: &'a str, n: &str) -> Option<(usize, &'a str)> {
    let i = tag.find(&format!(" {n}=\""))?;
    let from = i + n.len() + 3;
    Some((from, &tag[from..from + tag[from..].find('"')?]))
}
/// The names and the values of a tag, as they are written.
fn written(tag: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut left = tag.split_once(' ').map_or("", |t| t.1);
    std::iter::from_fn(move || {
        let (n, rest) = left.split_once("=\"")?;
        let (v, rest) = rest.split_once('"')?;
        left = rest;
        Some((n.trim(), v))
    })
}
/// The slot of a child: two of the same one are not together.
fn slot(n: &str) -> &str {
    ONE_OF.iter().find(|v| v.contains(&n)).map_or(n, |v| v[0])
}
pub(crate) type Link<'f> = &'f mut dyn FnMut(&str) -> Option<String>;
/// `piece` with what `more` says. `link` writes the one that leads there; with `kept` nothing is written yet, and those of `more` go as they are.
fn merge(piece: &str, more: &str, rule: &Rule, kept: bool, link: Link) -> String {
    let (end, of) = (tag_end(piece), tag_end(more));
    let mut o = piece[..end].to_string();
    for (n, v) in written(&more[..of]) {
        match value(&o, n).map(|(i, w)| i..i + w.len()) {
            Some(r) => o.replace_range(r, v),
            None => _ = write!(o, " {n}=\"{v}\""),
        }
    }
    let mut inside: Vec<std::borrow::Cow<str>> = pieces(content(piece)).into_iter().map(Into::into).collect();
    for x in pieces(content(more)) {
        let n = name(x);
        let at = inside.iter().position(|c| slot(name(c)) == slot(n));
        let deep = rule.inside.iter().find(|r| r.name == n);
        let new = match (deep, at.filter(|i| name(&inside[*i]) == n)) {
            (Some(r), _) if r.attrs.contains(&TO) => match value(&x[..tag_end(x)], TO).filter(|_| !kept) {
                None => x.to_string(),
                Some(v) => match link(&ooxml::xml::unescape(v.1.as_bytes())) {
                    // What is read there goes as it was: it is not in where it leads.
                    Some(l) => match value(&x[..tag_end(x)], "tooltip").filter(|_| value(&l, "tooltip").is_none() && l.ends_with("/>")) {
                        Some(t) => format!("{} tooltip=\"{}\"/>", &l[..l.len() - 2], t.1),
                        None => l,
                    },
                    None => continue,
                },
            },
            (Some(r), Some(i)) => merge(&inside[i], x, r, kept, link),
            (Some(r), None) if r.there => continue,
            (Some(r), None) => merge(&format!("<{n}/>"), x, r, kept, link),
            (None, _) => x.to_string(),
        };
        match at {
            Some(i) => inside[i] = new.into(),
            None => {
                let place = |n: &str| rule.order.iter().position(|k| *k == n);
                let own = place(n);
                let i = inside.iter().position(|c| own.is_some() && place(name(c)) > own).unwrap_or(inside.len());
                inside.insert(i, new.into());
            }
        }
    }
    if inside.is_empty() {
        return o + "/>";
    }
    o.push('>');
    inside.iter().for_each(|c| o.push_str(c));
    let _ = write!(o, "</{}>", name(piece));
    o
}
/// Puts it over the element that is written from there on. `link` makes the element of a link, with its relationship.
pub(crate) fn put(rule: &Rule, own: &Own, start: usize, o: &mut String, link: Link) {
    let Some(own) = own.as_ref().filter(|s| allowance::write(s.len())) else { return };
    let written = o.split_off(start);
    let mut s = merge(&written, own, rule, false, link);
    if let Some((i, v)) = value(&s[..tag_end(&s)], FIELD) {
        s.replace_range(i - FIELD.len() - 3..i + v.len() + 1, "");
    }
    o.push_str(&s);
}
pub(super) fn put_object(own: &Own, start: usize, o: &mut String, link: Link) {
    // It may be written as something else: a shape with a label that was a connector.
    let Some(rule) = own.as_ref().and_then(|s| OBJECTS.iter().find(|r| r.name == name(s))).filter(|r| r.name == name(&o[start..])) else { return };
    put(rule, own, start, o, link);
}
/// The link of an element of these, with its name instead of that of a click.
pub(super) fn over(click: Option<String>, letters: bool) -> Option<String> {
    click.map(|c| c.replace("a:hlinkClick", if letters { "a:hlinkMouseOver" } else { "a:hlinkHover" }))
}
/// Without what is the paint of its letters.
pub(super) fn bare(own: &Own) -> Own {
    from_odf(&BARE_LETTERS, own.as_deref())
}

#[cfg(test)]
#[path = "ppt_kept_tests.rs"]
mod tests;
