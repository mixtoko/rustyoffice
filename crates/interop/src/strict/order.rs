//! The order of the children of the elements that are changed most: each one at most once, but
//! those with `*`. What is not in the list of its element is said too, unless it is of an extension.
use super::tree::{Element, MC};
use super::Bad;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const X: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

/// Namespace, element, and its children. `a|b` go in the same place.
const ORDERS: &[(&str, &str, &str)] = &[
    (W, "pPr", "pStyle keepNext keepLines pageBreakBefore framePr widowControl numPr suppressLineNumbers pBdr shd tabs suppressAutoHyphens kinsoku wordWrap overflowPunct topLinePunct autoSpaceDE autoSpaceDN bidi adjustRightInd snapToGrid spacing ind contextualSpacing mirrorIndents suppressOverlap jc textDirection textAlignment textboxTightWrap outlineLvl divId cnfStyle rPr sectPr pPrChange"),
    (W, "pBdr", "top left bottom right between bar"),
    (W, "sectPr", "headerReference|footerReference* footnotePr endnotePr type pgSz pgMar paperSrc pgBorders lnNumType pgNumType cols formProt vAlign noEndnote titlePg textDirection bidi rtlGutter docGrid printerSettings sectPrChange"),
    (W, "tblPr", "tblStyle tblpPr tblOverlap bidiVisual tblStyleRowBandSize tblStyleColBandSize tblW jc tblCellSpacing tblInd tblBorders shd tblLayout tblCellMar tblLook tblCaption tblDescription tblPrChange"),
    (W, "tcPr", "cnfStyle tcW gridSpan hMerge vMerge tcBorders shd noWrap tcMar textDirection tcFitText vAlign hideMark headers cellIns|cellDel|cellMerge tcPrChange"),
    (W, "tcBorders", "top start|left bottom end|right insideH insideV tl2br tr2bl"),
    (W, "tblBorders", "top start|left bottom end|right insideH insideV"),
    (W, "style", "name aliases basedOn next link autoRedefine hidden uiPriority semiHidden unhideWhenUsed qFormat locked personal personalCompose personalReply rsid pPr rPr tblPr trPr tcPr tblStylePr*"),
    (W, "lvl", "start numFmt lvlRestart pStyle isLgl suff lvlText lvlPicBulletId legacy lvlJc pPr rPr"),
    (W, "abstractNum", "nsid multiLevelType tmpl name styleLink numStyleLink lvl*"),
    (W, "numbering", "numPicBullet* abstractNum* num* numIdMacAtCleanup"),
    (W, "styles", "docDefaults latentStyles style*"),
    (W, "sdt", "sdtPr sdtEndPr sdtContent"),
    (X, "worksheet", "sheetPr dimension sheetViews sheetFormatPr cols* sheetData sheetCalcPr sheetProtection protectedRanges scenarios autoFilter sortState dataConsolidate customSheetViews mergeCells phoneticPr conditionalFormatting* dataValidations hyperlinks printOptions pageMargins pageSetup headerFooter rowBreaks colBreaks customProperties cellWatches ignoredErrors smartTags drawing legacyDrawing legacyDrawingHF drawingHF picture oleObjects controls webPublishItems tableParts extLst"),
    (X, "workbook", "fileVersion fileSharing workbookPr workbookProtection bookViews sheets functionGroups externalReferences definedNames calcPr oleSize customWorkbookViews pivotCaches smartTagPr smartTagTypes webPublishing fileRecoveryPr* webPublishObjects extLst"),
    (X, "styleSheet", "numFmts fonts fills borders cellStyleXfs cellXfs cellStyles dxfs tableStyles colors extLst"),
    (X, "sheetView", "pane selection* pivotSelection* extLst"),
    (X, "dxf", "font numFmt fill alignment border protection extLst"),
    (X, "border", "start|left end|right top bottom diagonal vertical horizontal"),
    (X, "headerFooter", "oddHeader oddFooter evenHeader evenFooter firstHeader firstFooter"),
    (X, "cfRule", "formula* colorScale dataBar iconSet extLst"),
    (X, "table", "autoFilter sortState tableColumns tableStyleInfo extLst"),
    (X, "tableColumn", "calculatedColumnFormula totalsRowFormula xmlColumnPr extLst"),
    (X, "pivotTableDefinition", "location pivotFields rowFields rowItems colFields colItems pageFields dataFields formats conditionalFormats chartFormats pivotHierarchies pivotTableStyleInfo filters rowHierarchiesUsage colHierarchiesUsage extLst"),
    (A, "bodyPr", "prstTxWarp noAutofit|normAutofit|spAutoFit scene3d sp3d|flatTx extLst"),
    (A, "pPr", "lnSpc spcBef spcAft buClrTx|buClr buSzTx|buSzPct|buSzPts buFontTx|buFont buNone|buAutoNum|buChar|buBlip tabLst defRPr extLst"),
    (A, "rPr", RUN),
    (A, "endParaRPr", RUN),
    (A, "defRPr", RUN),
    (A, "ln", "noFill|solidFill|gradFill|pattFill prstDash|custDash round|bevel|miter headEnd tailEnd extLst"),
    (A, "effectLst", "blur fillOverlay glow innerShdw outerShdw prstShdw reflection softEdge"),
    (A, "tcPr", "lnL lnR lnT lnB lnTlToBr lnBlToTr cell3D noFill|solidFill|gradFill|blipFill|pattFill|grpFill headers extLst"),
    ("", "spPr", "xfrm custGeom|prstGeom noFill|solidFill|gradFill|blipFill|pattFill|grpFill ln effectLst|effectDag scene3d sp3d extLst"),
    (P, "sld", "cSld clrMapOvr transition timing extLst"),
    (P, "sldLayout", "cSld clrMapOvr transition timing hf extLst"),
    (P, "sldMaster", "cSld clrMap sldLayoutIdLst transition timing hf txStyles extLst"),
    (P, "cSld", "bg spTree custDataLst controls extLst"),
    (P, "presentation", "sldMasterIdLst notesMasterIdLst handoutMasterIdLst sldIdLst sldSz notesSz smartTags embeddedFontLst custShowLst photoAlbum custDataLst kinsoku defaultTextStyle modifyVerifier extLst"),
];
const RUN: &str = "ln noFill|solidFill|gradFill|blipFill|pattFill|grpFill effectLst|effectDag highlight uLnTx|uLn uFillTx|uFill latin ea cs sym hlinkClick hlinkMouseOver rtl extLst";

pub fn check(part: &str, root: &Element, bad: &mut Bad) {
    root.walk(&mut |e| {
        let Some((_, _, list)) = ORDERS.iter().find(|o| o.1 == e.name && (o.0 == e.ns || o.0.is_empty())) else { return };
        let (mut at, mut last) = (0, "");
        let places: Vec<&str> = list.split(' ').collect();
        // An alternative has the same place as what is in it.
        for c in e.children.iter().flat_map(|c| if c.ns == MC { c.children.first().map_or(&[][..], |x| &x.children) } else { std::slice::from_ref(c) }) {
            if c.ignored || c.ns.starts_with("http://schemas.microsoft.com/") {
                continue;
            }
            match places.iter().position(|p| p.trim_end_matches('*').split('|').any(|n| n == c.name)) {
                None => bad.say(part, format!("<{}> cannot be in <{}>", c.name, e.name)),
                Some(k) if k + 1 < at => bad.say(part, format!("<{}> goes before <{last}> in <{}>", c.name, e.name)),
                Some(k) if k + 1 == at && !places[k].ends_with('*') => bad.say(part, format!("<{}> after <{last}> in <{}>: only one can be there", c.name, e.name)),
                Some(k) => (at, last) = (k + 1, &c.name),
            }
        }
    });
}
