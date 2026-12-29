//! What each target feeds an input to (the same path the app takes when it opens a file), and
//! how its inputs are mutated.
use crate::mutate;
use crate::rng::Rng;
use crate::seeds::{self, PASSWORD};
use ooxml::Package;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// SVG import of RustyDraw (`odf::slides::svg_import`), then the shapes as the editor gets them; and as a picture.
    Svg,
    /// Encrypted OOXML (`EncryptionInfo`, Agile and Standard) and ODF (manifest encryption data),
    /// with the right password and a wrong one.
    Encryption,
    /// ODP (SMIL animations and transitions) and PPTX (`p:timing`), read, edited and converted.
    Slides,
    /// XLSX and ODS: cell styles, named styles, split and frozen panes; read, saved, converted.
    Sheets,
    /// DOCX: fields, drop caps and line numbering, read and laid out.
    Docx,
    /// Legacy .doc, .xls and .ppt, translated and read by the engines.
    Binary,
    /// WMF, EMF and EMF+ pictures, played to commands and painted.
    Metafile,
    /// Photos and other pictures as they are put in a document: EXIF orientation, turned upright.
    Picture,
    /// Shapes and charts copied in another window, and pages with the rules of their look.
    Clipboard,
    /// The charts of ODS, ODT and ODP and of their Office counterparts, converted there and back.
    Odf,
    /// Documents inside others (OLE, OOXML and ODF): what they have, taken out, changed and saved.
    Embedded,
    /// Plain text, Markdown and web pages, read as documents and written back.
    Plain,
    /// PDF import of RustyDraw: the file, its pages as an ODG, and that ODG as the editor reads it.
    Pdf,
    /// Redacted pages: what is under the areas does not change the PDF (`redact.rs`).
    Redact,
    /// Signed ODF and OOXML packages (XML-DSig, XAdES, certificates) and .p12 files.
    Signatures,
    /// Somebody typing in a new document of each kind, saved and opened again (`typing.rs`).
    #[cfg(feature = "typing")]
    Typing,
    /// Files of every kind opened by the whole app and written in other formats, PDF too (`convert.rs`).
    #[cfg(feature = "typing")]
    Convert,
    /// Messages to the server for agents, with a folder of documents (`mcp.rs`).
    #[cfg(feature = "typing")]
    Mcp,
    /// What GitHub answers about the versions there are (`updates.rs`).
    #[cfg(feature = "typing")]
    Updates,
}

pub const ALL: &[Target] = &[Target::Plain, Target::Svg, Target::Encryption, Target::Slides, Target::Sheets, Target::Docx, Target::Binary, Target::Metafile, Target::Picture, Target::Clipboard, Target::Odf, Target::Embedded, Target::Pdf, Target::Redact, Target::Signatures, #[cfg(feature = "typing")] Target::Typing, #[cfg(feature = "typing")] Target::Convert, #[cfg(feature = "typing")] Target::Mcp, #[cfg(feature = "typing")] Target::Updates];

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Target::Svg => "svg",
            Target::Encryption => "encryption",
            Target::Slides => "slides",
            Target::Sheets => "sheets",
            Target::Docx => "docx",
            Target::Binary => "binary",
            Target::Metafile => "metafile",
            Target::Picture => "picture",
            Target::Clipboard => "clipboard",
            Target::Odf => "odf",
            Target::Embedded => "embedded",
            Target::Plain => "plain",
            Target::Pdf => "pdf",
            Target::Redact => "redact",
            Target::Signatures => "signatures",
            #[cfg(feature = "typing")]
            Target::Typing => "typing",
            #[cfg(feature = "typing")]
            Target::Convert => "convert",
            #[cfg(feature = "typing")]
            Target::Mcp => "mcp",
            #[cfg(feature = "typing")]
            Target::Updates => "updates",
        }
    }
    pub fn from_name(n: &str) -> Option<Target> {
        ALL.iter().copied().find(|t| t.name() == n)
    }
    /// Seconds after which an input counts as a hang. Encrypted files may legitimately ask for
    /// up to ten million rounds of key derivation (the limit of [MS-OFFCRYPTO], and the cap of
    /// the ODF reader), which takes several seconds: only well beyond that is it a hang.
    pub fn hang_secs(self) -> u64 {
        match self {
            // A .p12 file may ask for as many rounds of key derivation.
            Target::Encryption | Target::Signatures => 30,
            // Each file is opened and written three times.
            #[cfg(feature = "typing")]
            Target::Convert => 15,
            _ => 5,
        }
    }
    pub fn seeds(self) -> Vec<Vec<u8>> {
        match self {
            Target::Svg => seeds::svg(),
            Target::Encryption => seeds::encryption(),
            Target::Slides => seeds::slides(),
            // And the books with greedy charts and with those of Office 2016, the first ones.
            Target::Sheets => seeds::sheets().into_iter().chain(seeds::charts().into_iter().take(6)).chain(seeds::knotted_drawings().expect("the seeds of the drawings that point at themselves")).collect(),
            Target::Docx => seeds::docx(),
            Target::Binary => seeds::binary(),
            Target::Metafile => seeds::metafiles(),
            Target::Picture => seeds::pictures(),
            Target::Clipboard => seeds::clipboard(),
            Target::Odf => seeds::charts(),
            Target::Embedded => seeds::embedded(),
            Target::Plain => seeds::plain(),
            Target::Pdf => seeds::pdf(),
            Target::Redact => (0..8u8).map(|k| (0..200).map(|i| (i as u8).wrapping_mul(37 + k * 2).wrapping_add(k)).collect()).collect(),
            Target::Signatures => seeds::signatures(),
            #[cfg(feature = "typing")]
            Target::Typing => crate::typing::seeds(),
            #[cfg(feature = "typing")]
            Target::Convert => crate::convert::seeds(),
            #[cfg(feature = "typing")]
            Target::Mcp => crate::mcp::seeds(),
            #[cfg(feature = "typing")]
            Target::Updates => crate::updates::seeds(),
        }
    }
    /// Values the format gives meaning to, for the XML mutator.
    fn dict(self) -> &'static [&'static str] {
        match self {
            #[cfg(feature = "typing")]
            Target::Typing => &[],
            #[cfg(feature = "typing")]
            Target::Mcp => crate::mcp::WORDS,
            #[cfg(feature = "typing")]
            Target::Updates => crate::updates::WORDS,
            #[cfg(feature = "typing")]
            Target::Convert => &[
                "0", "-1", "1", "4294967295", "1e308", "NaN", "", "rId1", "p:fade", "p:push", "p14:dur", "advTm", "advClick", "fast", "slow", "l", "r", "u", "d", "in", "out", "horz", "vert", "indefinite", "PT0S", "PT99999999S", "-5pt", "0cm", "1e308cm", "A1", "A1:XFD1048576",
                "PAGE", "true", "false", "none", "auto", "landscape", "#ffffff", "_blank", "http://example.org/a b\"", "#x",
            ],
            Target::Svg => &[
                "M0 0",
                "M1e308 1e308L-1e308-1e308",
                "M0 0A1e308 1e308 0 1 1 1 1",
                "M0 0a0 0 0 1 1 0 0",
                "M0 0C1 1 1 1 1 1S2 2 3 3Q4 4 5 5T6 6Z",
                "M NaN NaN L inf inf",
                "M0 0" ,
                "matrix(0 0 0 0 0 0)",
                "matrix(1e308 0 0 1e308 0 0)",
                "scale(1e308)",
                "scale(0)",
                "rotate(NaN)",
                "rotate(1e308 1e308 1e308)",
                "translate(1e308,1e308)",
                "skewX(90)",
                "skewY(-90)",
                "url(#x) none",
                "#fff",
                "#ffffffff",
                "rgb(300%,-5,1e9)",
                "rgba(1,2)",
                "0 0 0 0",
                "0 0 1e-300 1e-300",
                "-1e308 -1e308 1e308 1e308",
                "1e308mm",
                "1e308in",
                "-5pt",
                "fill:red;stroke-width:1e308",
                ";;::;",
            ],
            Target::Signatures => &[
                "#idSignedProperties",
                "#idPackageObject",
                "#",
                "",
                "content.xml",
                "../content.xml",
                "/word/document.xml?ContentType=x",
                "http://www.w3.org/TR/2001/REC-xml-c14n-20010315",
                "http://www.w3.org/TR/2001/REC-xml-c14n-20010315#WithComments",
                "http://www.w3.org/2001/10/xml-exc-c14n#",
                "http://www.w3.org/2000/09/xmldsig#enveloped-signature",
                "http://schemas.openxmlformats.org/package/2006/RelationshipTransform",
                "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256",
                "http://www.w3.org/2007/05/xmldsig-more#sha256-rsa-MGF1",
                "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha384",
                "http://www.w3.org/2000/09/xmldsig#sha1",
                "http://www.w3.org/2001/04/xmlenc#sha512",
                "http://uri.etsi.org/01903#SignedProperties",
                "AAAA",
                "====",
                "2026-12-22T10:00:00Z",
                "9999-99-99T99:99:99",
                "99999999999999999999999999999999999999",
                "rId1",
            ],
            Target::Encryption => &[
                "SHA1",
                "SHA256",
                "SHA384",
                "SHA512",
                "MD5",
                "AES",
                "RC4",
                "ChainingModeCFB",
                "ChainingModeCBC",
                "10000000",
                "10000001",
                "9999999",
                "128",
                "192",
                "256",
                "16",
                "64",
                "AAAA",
                "AA==",
                "====",
                "/////////////////////w==",
                "PBKDF2",
                "SHA-512",
                "ModifyPasswordInfo",
                "LoadReadonly",
                "urn:org:documentfoundation:names:experimental:office:manifest:argon2id",
                "http://www.w3.org/2001/04/xmlenc#aes256-cbc",
                "http://www.w3.org/2009/xmlenc11#aes256-gcm",
                "http://www.w3.org/2009/xmlenc11#aes128-gcm",
                "Blowfish CFB",
                "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256-1k",
                "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256",
                "http://www.w3.org/2000/09/xmldsig#sha256",
                "SHA1/1K",
                "SHA256/1K",
                "encrypted-package",
                "content.xml",
                "META-INF/manifest.xml",
                "mimetype",
            ],
            Target::Slides => &[
                "p159:morph",
                "byWord",
                "byChar",
                "!!a",
                "indefinite",
                "0s",
                "-1s",
                "1e308s",
                "NaNs",
                "99999999999ms",
                "0.5s;1s",
                "next",
                "id1.begin",
                "on-click",
                "with-previous",
                "after-previous",
                "main-sequence",
                "timing-root",
                "ooo-entrance-fly-in",
                "ooo-entrance-wipe",
                "ooo-exit-zoom",
                "ooo-emphasis-spin",
                "ooo-motionpath-custom",
                "from-left",
                "from-bottom",
                "M 0 0 L 1e308 NaN",
                "M 0 0 C 1 1 1 1",
                "x;y",
                "0;1;2",
                "visibility",
                "hidden",
                "remove",
                "freeze",
                "clickEffect",
                "afterEffect",
                "withEffect",
                "tmRoot",
                "mainSeq",
                "entr",
                "exit",
                "emph",
                "path",
                "barWipe",
                "topToBottom",
                "slow",
                "<p:grpSp>",
                "<a:chOff x=\"0\" y=\"0\"/>",
                "<a:chExt cx=\"0\" cy=\"0\"/>",
                "rot=\"5400000\"",
                "flipH=\"1\"",
                "textArchUp",
                "textCircle",
                "textDeflateInflateDeflate",
                "textNoShape",
                "fontwork-arch-up-curve",
                "fontwork-wave",
                "val 99999999999",
                "*/ 1 1 0",
            ],
            Target::Sheets => &[
                "A1",
                "XFD1048576",
                "XFE1048577",
                "A0",
                "ZZZZZZ99999999999",
                "$A$1",
                "A1:XFD1048576",
                "bottomRight",
                "bottomLeft",
                "topRight",
                "topLeft",
                "split",
                "frozen",
                "frozenSplit",
                "[Red]0.00;[Blue]-0.00;\"zero\";@",
                "General",
                "yyyy-mm-dd hh:mm:ss.000",
                "9223372036854775807-12-31T23:59:59",
                "-0001-02-29",
                "PT9999999999H",
                "#,##0.00 €",
                "Heading 1",
                "Normal",
                "4294967295",
                "HorizontalSplitMode",
                "VerticalSplitMode",
                "HorizontalSplitPosition",
                "VerticalSplitPosition",
                "ActiveSplitRange",
                "PositionRight",
                "PositionBottom",
                "table:style-name",
                "Default",
                "ce1",
                "=Table1[@Luz]",
                "Table1[[#This Row],[Mes]:[Luz]]",
                "Table1[[#Totals],[Luz]]",
                "Table1[#All]",
                "Table1[[[[[",
                "[1]Hoja1!A1",
                "'[2]Hoja 1'!A1:C9",
                "[1]Hoja1:H!A1",
                "[99999]H!A1",
                "[1]!nombre",
                "of:=['file:///d/o.xlsx'#$Hoja1.A1:.C3]",
                "of:=[''#$H.A1]",
                "'file:///d/o.xlsx'#$Hoja1",
                "file:///d/o.xlsx",
                "../../o.ods",
                "http://x.com/o.ods",
                "\\\\srv\\o.xlsx",
                "externalLinkPath",
                "refreshError",
                "Table1['[']'#'@]",
                "TableStyleMedium2",
                "table:display-filter-buttons",
                "table:contains-header",
                "Datos.A1:Datos.XFD1048576",
            ],
            Target::Docx => &[
                "PAGE \\* roman",
                "PAGE \\* ALPHABETIC",
                "PAGE \\* ordtext",
                "PAGE \\* CardText",
                "NUMPAGES \\* Hex",
                "SEQ x \\r 4294967295",
                "SEQ x \\r -5 \\* roman",
                "= 1/0",
                "= 99999999999999999999 * 1e308",
                "IF \"a\" = \"b\" \"c\" \"d\"",
                "DATE \\@ \"yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy\"",
                "DATE \\@ \"\"",
                "TIME \\@ \"HH:mm:ss.000\"",
                "REF missing",
                "PAGEREF _Ref1",
                "STYLEREF 1",
                "TOC \\o \"1-9\" \\h",
                "MERGEFIELD",
                "drop",
                "margin",
                "none",
                "begin",
                "separate",
                "end",
                "newPage",
                "newSection",
                "continuous",
                "lowerRoman",
                "upperLetter",
                "decimal",
                "around",
                "notBeside",
                "textCanUp",
                "textButtonPour",
                "val -99999999999",
            ],
            Target::Clipboard => &[
                "c:pt", "c:ptCount", "c:numCache", "c:strCache", "c:f", "c:ser", "c:barChart", "c:pieChart", "c:scatterChart", "c:bubbleChart", "c:surfaceChart", "c:valAx", "c:crossAx", "c:externalData", "c:userShapes",
                "c:dTable", "c:dispUnits", "c:custUnit val=\"0\"", "c:upDownBars", "c:dropLines", "c:hiLowLines", "c:multiLvlStrRef", "c:multiLvlStrCache", "c:lvl", "a:fld", "CELLRANGE", "c15:datalabelsRange", "c15:dlblRangeCache",
                "c:pivotSource", "c:extLst", "mc:AlternateContent", "Sheet1!$A$1:$XFD$1048576", "[1]Hoja!$A$1", "NaN", "INF", "r:id", "r:embed", "rId1",
                "<style>", "</style>", "<td class=xl65>", "<col width=64 span=2>", ".xl65{", "td,.b{", "border:.5pt solid windowtext;", "font:bold 1e9pt x;", "width:1e308cm", "!important", "/*", "}",
            ],
            Target::Binary | Target::Metafile | Target::Picture => &[],
            Target::Redact => &[],
            Target::Pdf => &[
                " 0 R", " 99999 0 R", " obj ", "endobj", "stream\n", "\nendstream", "xref\n0 1\n0000000000 65535 f \n", "trailer", "startxref\n0\n", "/Prev 0",
                "<<", ">>", "[", "]", "(", ")", "<", ">", "\\", "/Length 0", "/Length -1", "/Length 99999999", "/Filter/FlateDecode", "/Filter/LZWDecode",
                "/Filter[/ASCIIHexDecode/ASCII85Decode/RunLengthDecode]", "/DecodeParms<</Predictor 15/Columns 99999/Colors 4>>", "/Type/ObjStm/N 99999/First 0",
                "/Kids[1 0 R 1 0 R]", "/Count 99999", "/MediaBox[0 0 0 0]", "/MediaBox[0 0 1e308 -1e308]", "/Rotate 91", "/Resources 1 0 R", "/Parent 1 0 R",
                "/Encrypt<</Filter/Standard/V 2/R 3/Length 128/O<00>/U<00>/P -1>>", "/Width 99999/Height 99999", "/BitsPerComponent 16", "/ColorSpace[/Indexed/DeviceRGB 255<00>]",
                "/Subtype/Form/BBox[0 0 1 1]", "/XObject<</X 1 0 R>>", "/Font<</F 1 0 R>>", "/Encoding<</Differences[0/a/b]>>", "/ToUnicode 1 0 R", "/Subtype/Type0/Encoding/Identity-H",
                "/Subtype/Type3/CharProcs<</a 1 0 R>>/FontMatrix[1 0 0 1 0 0]", "q ", " Q", "1e308 0 0 1e308 0 0 cm ", "BT ", " ET", "/F 1e9 Tf ", "(abc) Tj ", "[(a) -99999 (b)] TJ ", "/X Do ",
                "0 0 m 1 1 l S ", "0 0 1 1 re f ", "0 0 1 1 2 2 c h B* ", "W n ", "/P sh ", "[1 0] 0 d ", "BI /W 1 /H 1 /BPC 8 /CS /G ID a EI ", "1 0 0 rg ", "/P scn ", "%%EOF",
                "begincodespacerange <00><FF> endcodespacerange", "1 beginbfrange <00><FF><0041> endbfrange", "1 beginbfchar <01><D83DDE00> endbfchar",
            ],
            Target::Plain => &["**", "***", "_", "~~", "`", "```", "<b>", "</b>", "[", "](", ")", "![", "> ", "- ", "1. ", "| a |", "|-|", "\n\n", "    ", "&#x0;", "<table>", "<td>", "</td>", "<pre>", "<ul><li>", "rowspan=1000 ", "colspan=1000 ", "<!--", "$$", "<!DOCTYPE a [", "<!DOCTYPE a>", "<?xml ?>", "<a>", "</a>", "<a b='1'/>", "<![CDATA[", "]]>", " id='t'", "<caption>"],
            Target::Embedded => &["Embed", "Link", "embed", "./Object 1", "./Object 1/Object 1", "../Object 1", "Object 1/content.xml", "/", "embeddings/objeto1.xlsx", "rId1", "Package", "Excel.Sheet.12", "position:absolute", "width:1e38pt", "0", "-1", "2147483647"],
            Target::Odf => &[
                "chart:bar",
                "chart:line",
                "chart:area",
                "chart:circle",
                "chart:ring",
                "chart:scatter",
                "chart:bubble",
                "chart:radar",
                "chart:filled-radar",
                "chart:stock",
                "secondary-y",
                "local-table.$B$2:.$B$5",
                "local-table.A1:local-table.AMJ1048576",
                "Datos.B2:Datos.B4 Datos.C2:Datos.C4",
                "Datos!$A$1:$XFD$1048576",
                "4294967295",
                "18446744073709551615",
                "-1",
                "NaN",
                "1e308",
                "1e308cm",
                "true",
                "percentStacked",
                "named-symbol",
                "step-center-y",
                "loext:data-table",
                "loext:display-units",
                "loext:data-labels-cell-range",
                "chart:data-label",
                "chart:mean-value",
                "ro:modern",
                "waterfall",
                "funnel",
                "clusteredColumn",
                "paretoLine",
                "boxWhisker",
                "treemap",
                "sunburst",
                "cx:subtotals",
                "cx:binCount",
                "cx:binSize",
                "cx:lvl",
                "text:list-item",
            ],
        }
    }
    /// One mutation, of the kind the input looks like.
    pub fn mutate_once(self, r: &mut Rng, b: &mut Vec<u8>, other: &[u8]) {
        #[cfg(feature = "typing")]
        if self == Target::Typing {
            return crate::typing::mutate(r, b);
        }
        let zip = b.starts_with(b"PK\x03\x04");
        let cfb = b.starts_with(&binary::CFB_MAGIC);
        let k = r.below(10);
        if k == 0 {
            return mutate::bytes(r, b, other);
        }
        match self {
            Target::Svg => mutate::xml(r, b, self.dict()),
            Target::Redact => mutate::bytes(r, b, other),
            Target::Plain if k < 5 => mutate::xml(r, b, self.dict()),
            Target::Pdf if k < 4 => {
                // A token of the format somewhere, in place of a few bytes or between them.
                let at = r.below(b.len() + 1);
                let cut = (at + r.below(8)).min(b.len());
                let t = r.pick(self.dict()).as_bytes();
                b.splice(at..cut, t.iter().copied());
            }
            #[cfg(feature = "typing")]
            Target::Mcp | Target::Updates if k < 8 => {
                let at = r.below(b.len() + 1);
                let cut = (at + r.below(12)).min(b.len());
                let t = r.pick(self.dict()).as_bytes();
                b.splice(at..cut, t.iter().copied());
            }
            Target::Clipboard if b.starts_with(b"<") && k < 7 => mutate::xml(r, b, self.dict()),
            Target::Clipboard if b.starts_with(mutate::CLIPPED) => mutate::clipped(r, b, other, self.dict()),
            _ if zip => mutate::zip_package(r, b, other, self.dict()),
            _ if cfb => mutate::compound(r, b, other, self.dict()),
            _ => mutate::bytes(r, b, other),
        }
    }
}

/// The home of who types: neither the settings nor the dictionaries, templates and recovery
/// copies of whoever runs the fuzzer, nor a way to their desktop.
#[cfg(feature = "typing")]
pub struct Home(pub std::path::PathBuf);
#[cfg(feature = "typing")]
impl Home {
    pub fn new() -> Home {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        // In memory if possible: each document is written to the disk for good.
        let shm = std::path::PathBuf::from("/dev/shm");
        let exe = std::env::current_exe().expect("the fuzzer has a path");
        let base = if shm.is_dir() { &shm } else { exe.parent().unwrap_or(&shm) };
        let home = base.join(format!("typing-home-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&home).expect("the home is made");
        for k in ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"] {
            std::env::set_var(k, &home);
        }
        for k in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XAUTHORITY", "AT_SPI_BUS_ADDRESS"] {
            std::env::remove_var(k);
        }
        // File pickers go through D-Bus, which without an address is looked for in the runtime
        // folder; the windows already open listen there too.
        std::env::set_var("XDG_RUNTIME_DIR", &home);
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}", home.join("no-bus").display()));
        // Nor is there a browser, a mail program, LibreOffice, a printer or `curl` to be found.
        std::env::set_var("PATH", home.join("no-programs"));
        Home(home)
    }
}
#[cfg(feature = "typing")]
impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What every target keeps between inputs: the fonts (loading them is slow).
#[derive(Default)]
pub struct Runner {
    fonts: render::Fonts,
    #[cfg(feature = "typing")]
    typist: Option<rustyoffice::typing::Typist>,
    #[cfg(feature = "typing")]
    home: Option<Home>,
}

/// At most this many slides or sheets are looked at one by one.
const MAX_EACH: usize = 16;

/// What is written must open in other programs. With `from`, only if what it was made from did:
/// an edited file keeps the parts it brought, good or bad, and the documents inside them.
#[track_caller]
pub(crate) fn whole(what: &str, from: Option<&[u8]>, b: &[u8]) {
    if from.is_none_or(sound) {
        let mut v = testdir::package::problems(b);
        if let Some(f) = from {
            but_missing(f, &mut v);
        }
        assert!(v.is_empty(), "{what}: other programs may not open it\n  {}", v.join("\n  "));
    }
}
/// A picture that an ODF named without having it goes through an OOXML as a link that says so, and goes back
/// as it was: other programs leave its place empty.
fn but_missing(office: &[u8], v: &mut Vec<String>) {
    if v.is_empty() {
        return;
    }
    let rels = testdir::package::parts(office).unwrap_or_default().into_iter().filter(|p| p.0.ends_with(".rels"));
    // As the check says them: `Pictures/`, that names nothing, is `Pictures` there.
    let missing: std::collections::HashSet<String> = rels.filter_map(|p| ooxml::xml::Node::read(&p.1).ok()).flat_map(|n| n.children).filter_map(|r| Some(ooxml::resolve("", r.attr("Target")?.strip_suffix(ooxml::outside::MISSING)?))).collect();
    v.retain(|p| {
        let name = p.split_once(": ").and_then(|p| p.1.strip_suffix(" is not there"));
        name.is_none_or(|n| !missing.contains(n))
    });
}
fn sound(b: &[u8]) -> bool {
    let inside = |v: Vec<(String, Vec<u8>)>| v.iter().all(|(_, d)| !d.starts_with(b"PK") || testdir::package::problems(d).is_empty());
    testdir::package::problems(b).is_empty() && testdir::package::parts(b).is_ok_and(inside)
}

/// What a document has inside is taken out, one of it is changed, and the rest is saved with it.
fn embedded(b: &[u8]) -> bool {
    let inside = |b: Vec<u8>| match binary::ole::inside(b) {
        binary::ole::Inside::Document(b, f) => {
            assert_eq!(ooxml::embedded::format(&b).map(|g| g.kind), Some(f.kind), "an object is not what it was said to be");
            true
        }
        binary::ole::Inside::Old { document, format, .. } => {
            assert_eq!(ooxml::embedded::format(&document).map(|g| g.kind), Some(format.kind), "a translated object is not what it was said to be");
            true
        }
        binary::ole::Inside::File { name, .. } => {
            assert_eq!(ooxml::embedded::clean_name(&name), name);
            false
        }
    };
    let mut ok = inside(b.to_vec());
    let new = ooxml::embedded::by_ext("xlsx").expect("a format of ours");
    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    if let Ok(mut e) = document::edit::Editor::new(b.to_vec()) {
        let all = e.embedded_objects();
        for id in all.iter().take(20) {
            let _ = e.embedded(*id);
            ok |= e.embedded_data(*id).is_some_and(&inside);
        }
        let s = e.start();
        if let Some(id) = all.first() {
            if e.set_embedded((s, s), *id, b"PK-new".to_vec(), &new, png.clone(), Some((90., 40.))).is_ok() {
                assert_eq!(e.embedded_data(*id).as_deref(), Some(&b"PK-new"[..]));
            }
            match e.bytes() {
                Ok(saved) => {
                    whole("a DOCX with another object", Some(b), &saved);
                    document::edit::Editor::new(saved).expect("an edited document is read again");
                }
                // The object that is changed may be broken inside: the rest is not written over.
                Err(x) => assert!(!sound(b), "an edited document is saved: {x:?}"),
            }
        }
    }
    if let Ok(mut e) = presentation::edit::Editor::new(b.to_vec()) {
        for i in 0..e.num().min(MAX_EACH) {
            let all = e.embedded_objects(i);
            for id in all.iter().take(20) {
                let _ = e.embedded(i, *id);
                ok |= e.embedded_data(i, *id).is_some_and(&inside);
            }
            if let Some(id) = all.first() {
                if e.set_embedded(i, *id, b"PK-new".to_vec(), &new, png.clone(), None).is_ok() {
                    assert_eq!(e.embedded_data(i, *id).as_deref(), Some(&b"PK-new"[..]));
                }
            }
        }
        if let Ok(saved) = e.bytes() {
            whole("a PPTX with another object", Some(b), &saved);
        }
    }
    if let Ok(q) = Package::from_bytes(b.to_vec()) {
        let mut r = Package::from_bytes(b.to_vec()).expect("it was read just before");
        if let (Ok(mut l), Ok(mut e)) = (spreadsheet::Workbook::from_package(&mut r, &mut |_| {}), spreadsheet::edit::Editor::from_package(q)) {
            for i in 0..l.sheets.len().min(MAX_EACH) {
                let n = l.sheets[i].controls.len().min(20);
                let all: Vec<usize> = (0..n).filter(|k| e.embedded_data(&l, i, *k).is_some_and(|b| { ok |= inside(b); true })).collect();
                if let Some(k) = all.first() {
                    if e.set_embedded(&mut l, i, *k, b"PK-new".to_vec(), new.prog, png.clone(), Some([10., 10., 90., 40.])).is_ok() {
                        assert_eq!(e.embedded_data(&l, i, *k).as_deref(), Some(&b"PK-new"[..]));
                    }
                }
                let _ = e.insert_embedded(&mut l, i, [5., 5., 60., 30.], b"PK-more".to_vec(), new.prog, png.clone());
            }
            if let Ok(saved) = e.bytes(&l) {
                whole("an XLSX with another object", Some(b), &saved);
            }
        }
    }
    // From ODF, with its pictures made and for other programs, and back.
    type Turn = fn(&[u8]) -> odf::ConvResult;
    let turns: [(Turn, Turn); 4] = [(odf::sheets::to_xlsx, odf::sheets::from_xlsx), (odf::text::to_docx, odf::text::from_docx), (odf::slides::to_pptx, odf::slides::from_pptx), (odf::slides::to_pptx, odf::slides::from_pptx_drawing)];
    for (to, from) in turns {
        let Ok(c) = to(b) else { continue };
        let c = std::sync::Arc::new(c.bytes);
        ok |= from(&c).is_ok();
        let c = ooxml::stand_in::painted(&c, &|_, _| Some(png.clone())).bytes.map_or(c, std::sync::Arc::new);
        if let Some(o) = odf::objects::for_office(&c) {
            whole("a file for Office with objects from ODF", Some(&c), &o.bytes);
        }
        ok |= from(&c).is_ok();
    }
    ok
}

fn plain(b: &[u8]) -> bool {
    use document::plain::{from_document, to_docx, Format};
    let mut ok = true;
    for f in [Format::Text, Format::Markdown, Format::Html] {
        let Ok((docx, _)) = to_docx(b, f) else { continue };
        // What is written for a file always has to be a document that is read.
        let d = Package::from_bytes(docx).ok().and_then(|mut q| document::Document::from_package(&mut q).ok());
        let d = d.expect("the document of a plain file is not read");
        let _ = from_document(&d, f, Some(b), "t");
        ok &= !d.sections.is_empty();
    }
    pasted(&String::from_utf8_lossy(b));
    pasted_in_cells(&String::from_utf8_lossy(b));
    table(b);
    brought(b);
    let _ = spellcheck::guess::guess(String::from_utf8_lossy(b).lines());
    ok
}
/// A web page pasted in a document.
fn pasted(html: &str) {
    for keep in [false, true] {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        let _ = e.paste_html_as((s, s), html, keep);
    }
}
/// A page whose rules say how it looks, in a document, in the cells of a sheet and as a workbook.
fn page_copied(b: &[u8]) -> bool {
    let html = String::from_utf8_lossy(b);
    for keep in [false, true] {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        if e.paste_html_as((s, s), &html, keep).is_ok() {
            whole("a page pasted", None, &e.bytes().expect("what was pasted is saved"));
        }
    }
    pasted_in_cells(&html);
    let _ = document::plain::to_docx(b, document::plain::Format::Html).map(|(b, _)| whole("a page opened", None, &b));
    spreadsheet::brought::page_to_xlsx(b, "a").is_ok_and(|(b, _)| {
        whole("a page as a workbook", None, &b);
        true
    })
}
/// A file that did not come whole, cut where its own bytes say: what is made of it is a package,
/// and reading it does no harm.
fn cut_short(b: &[u8]) {
    let at = b.iter().fold(b.len(), |h, c| h.wrapping_mul(31).wrapping_add(*c as usize)) % (b.len() + 1);
    let Some(x) = ooxml::salvage::salvage(&b[..at]) else { return };
    let open = || Package::from_bytes(x.clone()).expect("what is left of a cut file is not a package");
    if open().exists("word/document.xml") {
        let _ = document::Document::from_package(&mut open());
    }
    if open().exists("xl/workbook.xml") {
        let _ = spreadsheet::Workbook::from_package(&mut open(), &mut |_| {});
    }
    if open().exists("content.xml") {
        let _ = (odf::text::to_docx(&x), odf::sheets::to_xlsx(&x), odf::slides::to_pptx(&x));
    }
}
/// The same page pasted in a sheet: its tables, and the text around them.
fn pasted_in_cells(html: &str) {
    let first = spreadsheet::clip_table::read_html(html);
    let Some(t) = spreadsheet::clip_table::read_html_page(html) else { return assert!(first.is_none(), "the page lost its table") };
    let mut l = spreadsheet::csv::read(String::new(), "t".into());
    let mut e = spreadsheet::edit::Editor::from_csv(vec![], false);
    if e.to_excel(&mut l).is_ok() && e.paste_table(&mut l, 0, (1, 1), &t, true).is_ok() {
        let r = e.bytes(&l).map(|_| ());
        assert!(r.is_ok(), "a sheet with a pasted page is not saved: {r:?}");
    }
}
/// The same bytes as a page or an XML with tables: each one is what its sample says, and a workbook
/// with them is saved and read again with where they come from.
fn brought(b: &[u8]) {
    use spreadsheet::brought::{choices, extract};
    let Ok(c) = choices(b) else { return };
    assert!(c.best < c.list.len(), "the one that is chosen first is not there");
    let few = [0, c.best, c.list.len() - 1];
    let mut l = spreadsheet::csv::read(String::new(), "t".into());
    let mut e = spreadsheet::edit::Editor::from_csv(vec![], false);
    if e.to_excel(&mut l).is_err() {
        return;
    }
    let mut at = 0;
    for (n, k) in few.iter().enumerate().filter(|(n, k)| !few[..*n].contains(k)) {
        let x = &c.list[*k];
        let r = match extract(b, &x.which) {
            Ok(r) => r,
            Err(e) => panic!("what is offered cannot be brought: {e}"),
        };
        assert!(r.cut || r.size() == (x.rows, x.columns), "it is not what was offered");
        assert!(r.bytes() <= spreadsheet::brought::MAX_TOTAL + (1 << 20), "too much text");
        let to = format!("file:///t/{n}.xml");
        if let Ok(r) = e.put_brought(&mut l, 0, (at, 0), &r, Some((&to, &x.which))) {
            at = r.f1 + 2;
        }
    }
    let kept = e.brought(&l).0;
    let r = e.bytes(&l).unwrap_or_else(|e| panic!("a sheet with what was brought is not saved: {e}"));
    let mut q = Package::from_bytes(r).expect("what was saved is not a package");
    let l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).expect("what was saved is not read");
    let mut e = spreadsheet::edit::Editor::from_package(q).expect("what was saved is not edited");
    let again = e.brought(&l).0;
    let said = |v: &[spreadsheet::brought_edit::Link]| v.iter().map(|k| (k.range.a1(), k.target.clone(), k.which.clone())).collect::<Vec<_>>();
    assert_eq!(said(&kept), said(&again), "where it comes from was lost");
}
/// The same bytes as a CSV: opened as a workbook, and written again.
fn table(b: &[u8]) {
    // Imported with options: the types of the columns and the cuts come from the file itself.
    {
        use spreadsheet::csv::{self, ColumnKind};
        let (mut o, _) = csv::detect(b);
        let at = |i: usize| b.get(i).copied().unwrap_or(0) as usize;
        o.kinds = (0..6).map(|i| ColumnKind::ALL[at(i) % ColumnKind::ALL.len()]).collect();
        (o.point, o.join) = (at(6) % 2 == 1, at(7) % 2 == 1);
        let sample = csv::decode_with(&b[..b.len().min(64 << 10)], o.code);
        let cuts = csv::suggest_cuts(&sample, 0);
        for cuts in [None, Some(cuts), Some((0..9).map(|i| at(i) as u32).collect())] {
            o.cuts = cuts;
            if let Ok((l, mut e)) = csv::import(b, &o, "t") {
                let r = e.bytes(&l).map(|_| ());
                assert!(r.is_ok(), "an imported CSV is not saved: {r:?} {:?} {:?} {:?}", o.cuts, o.kinds, String::from_utf8_lossy(&b[..b.len().min(300)]));
            }
        }
    }
    let text = spreadsheet::csv::decode(b.to_vec());
    let mut l = spreadsheet::csv::read(text, "t".into());
    let mut e = spreadsheet::edit::Editor::from_csv(b.to_vec(), false);
    if e.to_excel(&mut l).is_ok() {
        let _ = e.csv_losses(&l);
        assert!(e.csv_bytes(&l).is_some(), "the CSV is not written");
    }
}

impl Runner {
    #[cfg(feature = "typing")]
    fn typing(&mut self, b: &[u8]) -> bool {
        let Ok(s) = std::str::from_utf8(b) else { return false };
        let home = self.home.get_or_insert_with(Home::new);
        self.typist.get_or_insert_with(Default::default).run(s, &home.0)
    }

    /// Feeds one input to the target. True if it was taken as a valid file (the fuzzer keeps
    /// those to mutate them further).
    pub fn run(&mut self, t: Target, b: &[u8]) -> bool {
        // As the program does.
        let _ = document::alt_chunk::RTF.set(|b| binary::rtf::to_docx(b).ok().map(|c| c.bytes));
        if matches!(t, Target::Slides | Target::Sheets | Target::Docx | Target::Odf) {
            nobody(b);
            cut_short(b);
        }
        match t {
            Target::Svg => self.svg(b),
            Target::Encryption => encryption(b),
            Target::Slides => self.slides(b),
            Target::Sheets => sheets(b),
            Target::Docx => self.docx(b),
            Target::Binary => self.binary(b),
            Target::Metafile => self.metafile(b),
            Target::Picture => picture(b),
            Target::Clipboard => self.clipboard(b),
            Target::Odf => odf(b),
            Target::Embedded => embedded(b),
            Target::Plain => plain(b),
            Target::Pdf => self.pdf(b),
            Target::Redact => crate::redact::run(b, &mut self.fonts),
            Target::Signatures => signatures(b),
            #[cfg(feature = "typing")]
            Target::Typing => self.typing(b),
            #[cfg(feature = "typing")]
            Target::Convert => crate::convert::run(b, &self.home.get_or_insert_with(Home::new).0),
            #[cfg(feature = "typing")]
            Target::Mcp => crate::mcp::run(b, &self.home.get_or_insert_with(Home::new).0),
            #[cfg(feature = "typing")]
            Target::Updates => rustyoffice::updates::read_answer(b) | rustyoffice::updates::read_package(b),
        }
    }

    /// Shapes and charts copied by another program: on a slide, in a sheet and as a drawing. And pages.
    fn clipboard(&mut self, b: &[u8]) -> bool {
        if b.starts_with(b"<") {
            return page_copied(b);
        }
        let as_there = presentation::edit::with_its_look(b);
        if as_there != b {
            self.pasted(&as_there);
        }
        self.pasted(b)
    }
    fn pasted(&mut self, b: &[u8]) -> bool {
        use presentation::edit::{ClippedChart, Editor};
        let mut e = Editor::blank();
        let ok = e.paste_bytes(0, b).is_ok();
        if ok {
            let b = e.bytes().expect("what was pasted is saved");
            whole("shapes pasted", None, &b);
            let mut q = ooxml::Package::from_bytes(b).expect("and it is a package");
            let _ = presentation::read(&mut q, &mut self.fonts, &mut |_| {}).expect("that is read");
        }
        if let Ok(q) = Editor::clip_as_drawing(b) {
            shapes_in_a_sheet(&q);
            shapes_in_a_document(&q);
        }
        if let Some(s) = presentation::edit::SheetShape::read(b) {
            use spreadsheet::shape_copy::{ChartCopy, LooseShape, Reference};
            let pictures = s.pictures.into_iter().map(|(id, ext, b)| (id, Reference::Picture(ext, b)));
            let links = s.links.into_iter().map(|(id, to)| (id, Reference::Link(to)));
            let charts = s.charts.into_iter().map(|(id, xml, book)| (id, Reference::Chart(ChartCopy::new(xml, book))));
            in_a_sheet(LooseShape { xml: s.xml, references: pictures.chain(links).chain(charts).collect(), size: (s.size.0 as f64, s.size.1 as f64) });
        }
        if let Some(c) = ClippedChart::read(b) {
            if let Some((target, xml)) = ClippedChart::link(b) {
                linked_everywhere(b, &target, &xml);
            }
            chart_everywhere(&c);
        }
        ok
    }
    fn svg(&mut self, b: &[u8]) -> bool {
        // As a picture of a document.
        self.metafile(b);
        let Ok(im) = odf::slides::svg_import::import(b, &mut self.fonts, Some((900., 700.))) else { return false };
        // What Insert > Image does with it: the ODG as a presentation, its first page drawn.
        let Ok(pptx) = odf::slides::to_pptx(&im.odg) else { return false };
        whole("SVG to PPTX", None, &pptx.bytes);
        let Ok(mut e) = presentation::edit::Editor::new(pptx.bytes) else { return false };
        e.draw(0, &mut self.fonts).is_ok()
    }

    fn pdf(&mut self, b: &[u8]) -> bool {
        // As the app opens it: with no password, then with the seed's; the pages as an ODG for the editor.
        let installed = |n: &str| n.starts_with("Liberation");
        let o = pdf_import::Options { installed: Some(&installed), ..Default::default() };
        let mut password = None;
        let doc = match pdf_import::Document::open(b.to_vec(), None) {
            Ok(d) => d,
            Err(pdf_import::Error::Password { .. }) => match pdf_import::Document::open(b.to_vec(), Some(seeds::PDF_PASSWORD)) {
                Ok(d) => {
                    password = Some(seeds::PDF_PASSWORD);
                    d
                }
                Err(_) => return false,
            },
            Err(_) => return false,
        };
        if doc.has_form() {
            fill_form(b, password);
        }
        let n = doc.page_count().min(MAX_EACH);
        let c = pdf_import::convert(&doc, 0..n, &o);
        let Ok(pptx) = odf::slides::to_pptx(&c.odg) else { return false };
        whole("PDF to PPTX", None, &pptx.bytes);
        let Ok(mut e) = presentation::edit::Editor::new(pptx.bytes) else { return false };
        taken_to_another(&mut e, true);
        e.draw(0, &mut self.fonts).is_ok()
    }

    fn slides(&mut self, b: &[u8]) -> bool {
        let pptx = match odf::kind(b) {
            Some(odf::Kind::Presentation | odf::Kind::Drawing) => match odf::slides::to_pptx(b) {
                Ok(c) => {
                    whole("ODP to PPTX", Some(b), &c.bytes);
                    c.bytes
                }
                Err(_) => return false,
            },
            _ => b.to_vec(),
        };
        let Ok(mut q) = Package::from_bytes(pptx.clone()) else { return false };
        let ok = presentation::read(&mut q, &mut self.fonts, &mut |_| {}).is_ok();
        lighter(&pptx);
        if let Ok(mut e) = presentation::edit::Editor::new(pptx.clone()) {
            taken_to_another(&mut e, testdir::package::problems(&pptx).is_empty());
            morph(&mut e, &mut self.fonts, b.len());
            // The masters of the notes and of the handouts, with one more thing in each.
            let mut page = e.notes_page();
            page.footer.push('ñ');
            let mut own = page.of_handouts().edges();
            own.header.push('&');
            page.handout = Some(Box::new(own));
            let _ = e.set_notes_page(&page);
            for i in 0..e.num().min(MAX_EACH) {
                let _ = e.effects(i);
                // Its comments answered, changed and resolved.
                let n = e.comments(i).len();
                for k in (0..n).rev().take(3) {
                    let _ = (e.reply_comment(i, k, "Eva", "more"), e.edit_comment(i, k, "changed"), e.resolve_comment(i, k, true));
                }
                if n > 3 {
                    let _ = e.delete_comment(i, n / 2);
                }
                let list = e.animation_list(i);
                let _ = e.advance(i);
                if e.animations_editable(i) && !list.is_empty() {
                    // The pane's edits on what was read.
                    let _ = e.set_animation_timing(i, list.len() - 1, 1, Some(2));
                    let _ = e.move_animation(i, 0, list.len() - 1);
                    let _ = e.delete_animation(i, 0);
                }
                // Its equations, with one more thing in them.
                if let Ok((_, v)) = e.draw(i, &mut self.fonts) {
                    for (f, t) in v.iter().flat_map(|f| f.text.iter().chain(f.cells.iter().map(|c| &c.text)).map(move |t| (f, t))).take(MAX_EACH) {
                        for k in t.checkpoints.iter().filter(|k| k.is_equation()).take(MAX_EACH) {
                            let at = presentation::edit::BodyPos { p: k.para, i: k.begin };
                            let Some(q) = e.equation_at(i, t.body, at) else { continue };
                            let mut row = presentation::equation::read_syntax(&presentation::equation::write_syntax(&q));
                            row.extend(presentation::equation::read_syntax("+ x"));
                            let _ = e.change_equation(i, f.id, t.body, at, &row);
                        }
                    }
                }
                // Groups edited from inside, as deep as they go.
                for _ in 0..4 {
                    let Ok((_, v)) = e.draw(i, &mut self.fonts) else { break };
                    let Some(g) = v.iter().find(|f| f.group) else { break };
                    if e.enter_group(i, g.id).is_err() {
                        break;
                    }
                }
                if e.inside_of().is_some() {
                    if let Some(f) = e.draw(i, &mut self.fonts).ok().and_then(|(_, v)| v.into_iter().next()) {
                        let _ = e.split_lines(i, &[f.id]);
                        let _ = e.delete_shapes(i, &[f.id]);
                    }
                    e.leave_groups();
                    e.undo(false);
                }
            }
            if let Ok(b) = e.bytes() {
                whole("an edited PPTX", Some(&pptx), &b);
            }
        }
        // Back to ODP: the animations and transitions written from what PPTX says.
        if let Ok(c) = odf::slides::from_pptx(&pptx) {
            whole("PPTX to ODP", Some(&pptx), &c.bytes);
        }
        ok
    }

    fn docx(&mut self, b: &[u8]) -> bool {
        let Ok(mut q) = Package::from_bytes(b.to_vec()) else { return false };
        let Ok(part) = q.primary() else { return false };
        let Ok(n) = q.xml(&part) else { return false };
        let Ok(d) = document::Document::read(&mut q, &part, &n, &mut Default::default()) else { return false };
        let _ = layout::layout(&d, &mut self.fonts);
        lighter(b);
        // Save as a web page, Markdown or text, which are read again.
        {
            use document::plain::{from_document, to_docx, Format};
            for f in [Format::Html, Format::Markdown, Format::Text] {
                let (text, _) = from_document(&d, f, None, "<t> & \"t\"");
                assert!(to_docx(&text, f).is_ok(), "what was written as {f:?} is not read");
            }
        }
        // What saving an edited copy does with it.
        if let Ok(c) = odf::text::from_docx(b) {
            whole("DOCX to ODT", Some(b), &c.bytes);
        }
        if let Ok(r) = odf::text::to_rtf(b, &mut |_, _| None) {
            if let Ok(c) = binary::rtf::to_docx(&r.bytes) {
                whole("RTF of a DOCX to DOCX", None, &c.bytes);
            }
        }
        if d.linked_boxes {
            let r = document::redact::redact(&d);
            let _ = layout::layout(&r.doc, &mut self.fonts);
            if let Ok(e) = document::edit::Editor::new(b.to_vec()) {
                linked_boxes(e, b);
            }
        }
        if let Some(mut e) = document::edit::Editor::new(b.to_vec()).ok().filter(|e| e.protection().is_some()) {
            // Whatever may be changed of what is protected is still what may be changed afterwards.
            let n = e.open_zones().len();
            e.open_ranges();
            for k in 0..n.min(20) {
                let Some(z) = e.open_zones().get(k).copied() else { break };
                let _ = e.write(z, "", &[]);
                let Some(z) = e.open_zones().get(k).copied() else { break };
                let _ = e.write((z.0, z.0), "a", &[]).and_then(|s| e.split(s)).and_then(|s| e.paste_html(s, "<p><b>b</b></p><p>c</p>"));
            }
            if n > 0 {
                let all = (e.start(), e.final_());
                let _ = e.write(all, "", &[]);
                assert_eq!(e.open_zones().len(), n, "none of them goes nor comes");
                let saved = e.bytes().expect("a protected document is saved");
                whole("a protected DOCX", Some(b), &saved);
                let mut e = document::edit::Editor::new(saved).expect("a protected document is read again");
                assert_eq!(e.open_zones().len(), n, "they are saved");
            }
        }
        if let Some(mut e) = document::edit::Editor::new(b.to_vec()).ok().filter(|e| e.toc_count() > 0) {
            // Its tables of contents, made again with what they say of their entries.
            for k in 0..e.toc_count().min(5) {
                let at = (e.start(), e.start());
                if let Some(o) = e.toc_options_of(k) {
                    let _ = e.put_toc_of(at, Some(k), &o, &|p| Some(p as usize % 9));
                }
            }
            let _ = layout::layout_editable(&e.doc, &mut self.fonts);
            let saved = e.bytes().expect("a document with its indexes made again is saved");
            whole("a DOCX with its indexes made again", Some(b), &saved);
            document::edit::Editor::new(saved).expect("and it is read again");
        }
        if !d.named_sections.is_empty() {
            if let Ok(mut e) = document::edit::Editor::new(b.to_vec()) {
                // Shown, each one can be taken away, and what is left is still read.
                let at = (e.start(), e.start());
                let _ = e.work_out_sections(at);
                for s in e.named_sections().into_iter().take(20) {
                    let _ = e.change_named_section(at, &s.name, &document::NamedSection { hidden: false, protected: false, ..s.clone() });
                    let _ = e.remove_named_section(at, &s.name);
                }
                let _ = layout::layout_editable(&e.doc, &mut self.fonts);
                let saved = e.bytes().expect("an edited document is saved");
                whole("an edited DOCX", Some(b), &saved);
                document::edit::Editor::new(saved).expect("an edited document is read again");
            }
        }
        true
    }

    fn metafile(&mut self, b: &[u8]) -> bool {
        use render::{Canvas, Command, Painter};
        let _ = render::metafile::size(b);
        if !render::metafile::is_metafile(b) {
            return false;
        }
        // As the painter shows it, whole and cropped, and as a PDF takes it.
        const SIDE: usize = 200;
        let data = std::sync::Arc::new(b.to_vec());
        let image = |clip| Command::Image { x: 0., y: 0., w: SIDE as f32, h: SIDE as f32, data: data.clone(), clip };
        let mut px = vec![0u32; SIDE * SIDE];
        let mut p = Painter::default();
        for clip in [[0.; 4], [0.4, 0.1, 0.2, 0.]] {
            p.paint(&mut Canvas::new(&mut px, SIDE, SIDE), &[image(clip)], 1., 0., 0.);
        }
        render::metafile::expand(&[image([0.; 4])], &mut None).is_some()
    }

    fn binary(&mut self, b: &[u8]) -> bool {
        let _ = binary::kind(b);
        if b.starts_with(b"PK") {
            let Ok(c) = binary::xlsb::to_xlsx(b) else { return false };
            whole("XLSB to XLSX", Some(b), &c.bytes);
            if let Ok(mut q) = Package::from_bytes(c.bytes) {
                let _ = spreadsheet::Workbook::from_package(&mut q, &mut |_| {});
            }
            return true;
        }
        let mut ok = false;
        if let Ok(plain) = encryption::legacy::decrypt(b, PASSWORD) {
            // Its marks are cleared, so this goes one level deep.
            ok = !encryption::legacy::is_encrypted(&plain) && self.binary(&plain);
        }
        for c in [binary::doc::to_docx(b), binary::rtf::to_docx(b)].into_iter().flatten() {
            ok = true;
            whole("DOC or RTF to DOCX", None, &c.bytes);
            if let Ok(mut q) = Package::from_bytes(c.bytes) {
                if let Some((part, n)) = q.primary().ok().and_then(|p| q.xml(&p).ok().map(|n| (p, n))) {
                    let _ = document::Document::read(&mut q, &part, &n, &mut Default::default());
                }
            }
        }
        if let Ok(c) = binary::xls::to_xlsx(b) {
            ok = true;
            whole("XLS to XLSX", None, &c.bytes);
            if let Ok(mut q) = Package::from_bytes(c.bytes) {
                let _ = spreadsheet::Workbook::from_package(&mut q, &mut |_| {});
            }
        }
        if let Ok(c) = binary::ppt::to_pptx(b) {
            ok = true;
            whole("PPT to PPTX", None, &c.bytes);
            if let Ok(mut q) = Package::from_bytes(c.bytes) {
                let _ = presentation::read(&mut q, &mut self.fonts, &mut |_| {});
            }
        }
        ok
    }
}

/// Checks the signatures of a package as the app does when it opens one, and removes them as
/// saving does; or opens a .p12 file and signs with it.
fn signatures(b: &[u8]) -> bool {
    let now = signatures::date::now();
    if b.starts_with(b"PK") {
        let store = seeds::signature_roots();
        let signed = signatures::is_signed(b);
        let r = signatures::verify(b, Some(&store), now);
        if signed {
            let _ = signatures::strip(b.to_vec());
        }
        return r.signatures.iter().any(|s| s.status == signatures::Status::Valid);
    }
    if signatures::pades::is_pdf(b) {
        let start = std::time::Instant::now();
        let r = signatures::verify(b, Some(&seeds::signature_roots()), now);
        // What is asked before signing it, and the update that is to be signed.
        let _ = signatures::pades::unseen(b, None, now);
        let new = || pdf_import::signed::New { reserve: 64, ..Default::default() };
        let _ = pdf_import::signed::prepare(b, None, &new(), None);
        let draw = |w: f64, h: f64| Some(pdf_import::signed::Drawing { content: format!("0 0 {w} {h} re f"), picture: None });
        let look = pdf_import::signed::Look { page: 0, place: [0.1, 0.1, 0.4, 0.2], draw: &draw };
        if let Ok(p) = pdf_import::signed::prepare(b, None, &new(), Some(&look)) {
            let out = p.finish(&[0x30, 0]).expect("room for a signature");
            assert!(out.starts_with(b), "signing a PDF changes what it was");
            if let Err(e) = pdf_import::check_signed(b, &out, None) {
                panic!("signing a PDF: {e}");
            }
        }
        // Those of its fields that wait for it.
        for e in pdf_import::signed::empty(b, None).unwrap_or_default().iter().take(4) {
            assert!(e.place.is_none_or(|[l, t, r, b]| 0. <= l && l < r && r <= 1. && 0. <= t && t < b && b <= 1.), "the box of a field out of its page");
            let new = pdf_import::signed::New { field: Some(e.object), reason: e.reasons.first().cloned(), hash: "SHA256".into(), ..new() };
            if let Ok(p) = pdf_import::signed::prepare(b, None, &new, Some(&look)) {
                assert!(e.problem.is_none(), "a field that asks for what cannot be done was signed");
                let out = p.finish(&[0x30, 0]).expect("room for a signature");
                assert!(out.starts_with(b), "signing a field of a PDF changes what it was");
                if let Err(e) = pdf_import::check_signed(b, &out, None) {
                    panic!("signing a field of a PDF: {e}");
                }
                assert!(pdf_import::signed::empty(&out, None).is_ok_and(|v| v.iter().all(|x| x.object != e.object)), "a field that was signed is still to be signed");
            }
        }
        assert!(start.elapsed().as_secs() < 10, "the signatures of a PDF take too long");
        return r.signatures.iter().any(|s| s.status == signatures::Status::Valid);
    }
    match signatures::pkcs12::open(b, seeds::P12_PASSWORD) {
        Ok(id) => {
            let o = signatures::odf::Options { now, ..Default::default() };
            let signed = signatures::sign(&seeds::signature_document(), &id, &o).expect("a document signed with a key that opened");
            assert!(signatures::verify(&signed, None, now).worst() == Some(signatures::Status::Valid), "what is signed must verify");
            true
        }
        Err(_) => {
            let _ = signatures::pkcs12::open(b, "");
            false
        }
    }
}
/// The shapes of a slide over the cells of a workbook.
fn shapes_in_a_sheet(pptx: &[u8]) {
    use odf::slides::to_sheet::{for_sheet, Reference as From};
    use spreadsheet::shape_copy::{ChartCopy, LooseShape, Reference};
    let Ok(s) = for_sheet(pptx) else { return };
    let references = s.references.into_iter().map(|(id, r)| (id, match r {
        From::Picture(ext, b) => Reference::Picture(ext, b),
        From::Link(to) => Reference::Link(to),
        From::Chart(xml, book) => Reference::Chart(ChartCopy::new(xml, book)),
    }));
    in_a_sheet(LooseShape { xml: s.xml, references: references.collect(), size: (s.size.0 as f64 / 9525., s.size.1 as f64 / 9525.) });
}
fn in_a_sheet(shape: spreadsheet::shape_copy::LooseShape) {
    let mut q = spreadsheet::blank::template("Data");
    let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).expect("a new workbook is read");
    let mut e = spreadsheet::edit::Editor::from_package(q).expect("and edited");
    if shape.is_sound() && e.paste_shape(&mut l, 0, (1, 1), &shape, "Data").is_ok() {
        let b = e.bytes(&l).expect("a workbook with pasted shapes is saved");
        whole("shapes pasted in a sheet", None, &b);
    }
}

/// The same in the line of a text.
fn shapes_in_a_document(pptx: &[u8]) {
    let Ok(d) = odf::slides::to_writer::for_writer(pptx, 5_000_000, 5_000_000) else { return };
    let pictures = d.pictures.into_iter().map(|p| (p.data, p.ext, p.kind)).collect();
    let g = document::edit::NewGraphic { graphic: &d.graphic, name: &d.name, description: d.description.as_deref(), size: (d.width, d.height), pictures, charts: d.charts, names: odf::slides::to_writer::NAME };
    let mut e = document::edit::Editor::blank();
    let at = e.start();
    if e.insert_graphic((at, at), &g).is_ok() {
        let b = e.bytes().expect("a document with pasted shapes is saved");
        whole("shapes pasted in a document", None, &b);
        document::edit::Editor::new(b).expect("and read again");
    }
}

/// A chart linked to a workbook, that is not read: in a document and on a slide, saved as ODF and back.
fn linked_everywhere(b: &[u8], target: &str, xml: &[u8]) {
    let mut e = presentation::edit::Editor::blank();
    if e.paste_linked_chart(0, b).is_ok() {
        let b = e.bytes().expect("what was pasted is saved");
        whole("linked chart on a slide", None, &b);
        if let Ok(c) = odf::slides::from_pptx(&b) {
            whole("linked chart in an ODP", None, &c.bytes);
            let _ = odf::slides::to_pptx(&c.bytes);
        }
    }
    let mut e = document::edit::Editor::blank();
    let s = e.start();
    if e.paste_linked_chart((s, s), xml, target, (300., 200.), None).is_ok() {
        assert!(e.linked_charts().iter().all(|l| l.1.target == target));
        let b = e.bytes().expect("what was pasted is saved");
        whole("linked chart in a document", None, &b);
        if let Ok(c) = odf::text::from_docx(&b) {
            whole("linked chart in an ODT", None, &c.bytes);
            let _ = odf::text::to_docx(&c.bytes);
        }
    }
}
/// The chart that arrived, in a sheet and in a document.
fn chart_everywhere(c: &presentation::edit::ClippedChart) {
    let mut q = spreadsheet::blank::template("A");
    let Ok(mut l) = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}) else { return };
    let Ok(mut e) = spreadsheet::edit::Editor::from_package(q) else { return };
    let _ = e.copy_of_chart(&mut l, 0, (0, 0), (100., 100.), &c.xml, None);
    if e.paste_chart(&mut l, 0, (0, 0), (100., 100.), &c.xml, "Data", c.description.as_deref()).is_ok() {
        let b = e.bytes(&l).expect("a workbook with a pasted chart is saved");
        whole("a pasted chart", None, &b);
        let m = spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(b).expect("and it is a package"), &mut |_| {}).expect("that is read");
        assert_eq!(m.sheets.len(), 2, "with the sheet of its data");
    }
}

/// The lighter copy of a document of Office: all of it can be read again.
fn lighter(b: &[u8]) {
    let Ok(mut q) = Package::from_bytes(b.to_vec()) else { return };
    let o = render::lighter::Options { dpi: Some(96), drop_hidden: true };
    if render::lighter::lighter(&mut q, &o, &[]).is_ok_and(|r| r.changed > 0) {
        let b = q.write().expect("a lighter copy is written");
        Package::from_bytes(b).expect("a lighter copy is read");
    }
}

/// What inserting a picture does with it, and then drawing it.
fn picture(b: &[u8]) -> bool {
    use render::{image_read, orientation};
    let Some((w, h)) = image_read::dimensions(b) else { return false };
    let _ = image_read::color_type(b);
    if w as u64 * h as u64 > render::canvas::MAX_PIXELS {
        return true;
    }
    let o = orientation::of(b);
    let r = orientation::upright(b.to_vec());
    if r != b {
        assert_eq!(orientation::of(&r), 1, "it would be turned again");
        let size = image_read::dimensions(&r).expect("a turned picture is read");
        assert_eq!(size, if o > 4 { (h, w) } else { (w, h) });
        assert!(image_read::decode(&r).is_some(), "a turned picture is decoded");
    } else {
        // With other colours, which reads it whole and writes it again.
        let look = ooxml::picture::Look { bright: 0.2, contrast: -0.3, tone: ooxml::picture::Tone::Grey, alpha: 0.5, clear: Some([255; 3]) };
        let _ = render::look::adjusted(&std::sync::Arc::new(b.to_vec()), look.into());
        let changes = [Some(0xFF0000), None].map(|to| render::recolor::Change { from: 0x203040, tolerance: 30, to });
        if let Ok(Some((b, _))) = render::recolor::replace(b, &changes) {
            assert_eq!(image_read::dimensions(&b), Some((w, h)), "other colours, the same size");
        }
        if w as u64 * h as u64 <= 200_000 {
            if let Ok(mut p) = render::cut_out::Photo::open(b, [0.1, 0., 0.2, 0.3], (90., 60.), &Default::default()) {
                p.cut().mark(&[[0.2, 0.2], [0.6, 0.7]], 0.02, true);
                p.cut().mark(&[[0.9, 0.1]], 0.05, false);
                assert!(p.seen(true).is_some());
                if let Some(b) = p.done() {
                    assert_eq!(image_read::dimensions(&b), Some(p.size()), "without its background, the size that was said");
                }
            }
        }
        // Cropped in a slide, and then in a lighter copy.
        let mut e = presentation::edit::Editor::blank();
        let ext = if b.starts_with(b"\x89PNG") { "png" } else { "jpeg" };
        if let Ok(id) = e.insert_image(0, b.to_vec(), ext, w, h) {
            let _ = e.set_crop(0, id, [0.2, 0.1, 0.3, 0.], [10., 10., 100., 50.]);
            lighter(&e.bytes().expect("a slide with a picture is saved"));
        }
    }
    true
}

fn encryption(b: &[u8]) -> bool {
    use encryption::{legacy, odf, office};
    let mut ok = false;
    if office::is_encrypted_package(b) || b.starts_with(&binary::CFB_MAGIC) {
        // The LibreOffice test file has its own password.
        ok |= match office::decrypt_checked(b, PASSWORD) {
            Err(encryption::Error::WrongPassword) => office::decrypt_checked(b, "secret").is_ok(),
            r => r.is_ok(),
        };
        let _ = office::decrypt(b, "wrong");
        ok |= legacy::decrypt(b, PASSWORD).is_ok();
        let _ = legacy::decrypt_default(b);
    }
    if odf::is_encrypted(b) || b.starts_with(b"PK") {
        ok |= odf::decrypt(b, PASSWORD).is_ok();
        let _ = odf::decrypt(b, "wröng");
    }
    ok | restrictions(b)
}

/// Password to modify and read-only recommendation: read, checked, changed and removed.
fn restrictions(b: &[u8]) -> bool {
    use encryption::modify::{self, Modify, Verifier};
    let legacy = Modify::from_legacy(b);
    let _ = Modify::from_odf(b);
    let Ok(mut q) = Package::from_bytes(b.to_vec()) else { return legacy.any() };
    let m = modify::read(&mut q);
    match &m.verifier {
        // Millions of rounds are allowed, and only cost time.
        Some(Verifier::Spun { spin: n, .. } | Verifier::Pbkdf2 { iterations: n, .. }) if *n > 5000 => {}
        Some(v) => {
            let _ = v.check("clave");
        }
        None => {}
    }
    for wanted in [Modify::default(), Modify { recommended: !m.recommended, ..m.clone() }, Modify { recommended: true, verifier: Some(Verifier::Short(7)) }] {
        if let Ok((b, _)) = modify::apply(b.to_vec(), &wanted, None) {
            if let Ok(mut q) = Package::from_bytes(b) {
                let _ = modify::read(&mut q);
            }
        }
    }
    m.any()
}

/// The personal data out of a file: it can still be read, and the second time there is nothing left.
fn nobody(b: &[u8]) {
    use ooxml::private::People;
    let Some(x) = People::new(true).remove(&std::sync::Arc::new(b.to_vec())) else { return };
    let x = std::sync::Arc::new(x);
    assert!(Package::from_shared(x.clone()).is_ok(), "without names it is no longer a package");
    assert!(People::new(true).remove(&x).is_none(), "there were names left");
}
/// Every conversion the file allows, twice: what is written must be read without surprises too.
fn odf(b: &[u8]) -> bool {
    let to = |b: &[u8]| match odf::kind(b) {
        Some(odf::Kind::Sheet) => odf::sheets::to_xlsx(b).ok().map(|c| (0, c.bytes)),
        Some(odf::Kind::Text) => odf::text::to_docx(b).ok().map(|c| (1, c.bytes)),
        Some(_) => odf::slides::to_pptx(b).ok().map(|c| (2, c.bytes)),
        None => None,
    };
    let from = |k: usize, b: &[u8]| match k {
        0 => odf::sheets::from_xlsx(b),
        1 => odf::text::from_docx(b),
        _ => odf::slides::from_pptx(b),
    };
    if odf::kind(b).is_none() {
        let mut ok = false;
        for k in 0..3 {
            if let Ok(c) = from(k, b) {
                ok = true;
                whole("OOXML to ODF", Some(b), &c.bytes);
                if let Some((_, again)) = to(&c.bytes) {
                    whole("ODF of an OOXML to OOXML", Some(&c.bytes), &again);
                }
            }
        }
        return ok;
    }
    let Some((k, office)) = to(b) else { return false };
    whole("ODF to OOXML", Some(b), &office);
    if odf::text::is_master(b) {
        chapters(b);
    }
    let Ok(mut q) = Package::from_bytes(office.clone()) else { return false };
    for n in 1..=8 {
        for folder in ["xl", "word", "ppt"] {
            for name in ["chart", "chartEx", "chartex"] {
                let name = format!("{folder}/charts/{name}{n}.xml");
                if let (Ok(x), Ok(part)) = (q.xml(&name), q.part(&name)) {
                    chart(&x, &part);
                }
            }
        }
    }
    if let Ok(c) = from(k, &office) {
        // What it has inside goes back byte by byte, as good as it came: only that is not looked at.
        if testdir::package::problems(&office).is_empty() {
            let mut v: Vec<String> = testdir::package::problems(&c.bytes).into_iter().filter(|p| !p.starts_with("Embedded ")).collect();
            // A chart that nobody changed goes back as it came too, with the styles that it said wrong.
            // Not one that others could not read: that one is made again.
            if v.iter().any(|p| p.starts_with("Chart ")) {
                let said = |p: &str| p.split_once(": ").map(|x| x.1.to_string()).filter(|t| t.contains(" style"));
                let before: Vec<String> = testdir::package::problems(b).iter().filter_map(|p| said(p)).collect();
                // Of a file with a part that cannot be read, only that one is known.
                let known = testdir::package::parts(b).is_ok();
                v.retain(|p| !p.starts_with("Chart ") || said(p).is_none_or(|t| known && !before.contains(&t)));
            }
            but_missing(&office, &mut v);
            assert!(v.is_empty(), "OOXML of an ODF to ODF: other programs may not open it\n  {}", v.join("\n  "));
        }
        versions(b, &c.bytes);
        if let Ok(Some(m)) = odf::unknown::carry(std::io::Cursor::new(b), &c.bytes) {
            if testdir::package::problems(b).is_empty() {
                whole("ODF with the files that others put in it", Some(&c.bytes), &m);
            }
        }
        // The macros of the file go on in the new one, byte by byte: as good as they came.
        if let Ok(m) = odf::macros::carry(std::io::Cursor::new(b), &c.bytes) {
            if testdir::package::problems(b).is_empty() {
                whole("ODF with the macros it had", Some(&c.bytes), &m.bytes);
            }
        }
    }
    true
}

/// The versions a file keeps: read, carried to the new one, and one more and one less.
fn versions(b: &[u8], new: &[u8]) {
    use odf::versions::{any, carry, change, list, open, Change, Version};
    if !any(std::io::Cursor::new(b)) {
        return;
    }
    if let Ok((v, _)) = list(b) {
        for v in v.iter().take(4) {
            let _ = open(b, &v.name);
        }
    }
    let Ok(kept) = carry(std::io::Cursor::new(b), new) else { return };
    let good = testdir::package::problems(b).is_empty();
    let from = good.then_some(new).unwrap_or(b);
    whole("ODF with the versions it had", Some(from), &kept);
    let Ok(more) = change(&kept, &Change::Add(Version { comment: "x".into(), ..Default::default() })) else { return };
    whole("ODF with one version more", Some(from), &more);
    let (all, _) = list(&more).expect("the list just written is read");
    if let Some(v) = all.first() {
        let less = change(&more, &Change::Remove(v.name.clone())).expect("a version of the list is taken away");
        whole("ODF with one version less", Some(from), &less);
    }
}

/// Text boxes that go on in others: unlinked, linked again and taken away one by one.
fn linked_boxes(mut e: document::edit::Editor, b: &[u8]) {
    use document::edit::TextPos;
    let mut boxes = vec![];
    for s in &e.doc.sections {
        document::paragraphs(&s.blocks, &mut |p| {
            for i in 0..p.chunks.len().min(40) as u32 {
                boxes.extend(e.object_at(TextPos { p: p.id, i }));
            }
        });
    }
    boxes.truncate(8);
    let at = (e.start(), e.start());
    for (k, id) in boxes.iter().enumerate() {
        let _ = e.box_links(*id);
        let _ = e.unlink_box(at, *id);
        if let Some(next) = boxes.get(k + 1) {
            let _ = e.link_boxes(at, *id, *next);
        }
        let _ = e.shape_text(*id);
        for w in e.writable_shapes(*id, (100., 50.)) {
            if let Some((_, end)) = w.text {
                let _ = e.write((end, end), "x", &[]);
            } else {
                let _ = e.write_first(at, *id, w.shape, |e, s| e.write(s, "x", &[]));
            }
        }
    }
    for id in &boxes {
        let _ = e.delete_object((e.start(), e.start()), *id);
    }
    let saved = e.bytes().expect("an edited document is saved");
    whole("a DOCX with its boxes edited", Some(b), &saved);
    document::edit::Editor::new(saved).expect("an edited document is read again");
}

/// A master document with something in the place of its chapters: another text, and its own.
fn chapters(b: &[u8]) {
    let Ok(all) = odf::text::chapters(b) else { return };
    let found: Vec<bool> = (0..all.len().min(12)).map(|k| k % 3 != 2).collect();
    let Ok(c) = odf::text::master_to_docx(b, &found) else { return };
    whole("a master to OOXML", Some(b), &c.bytes);
    // Its chapters the other way round, and a new one.
    if let Ok(v) = odf::text::pieces(b) {
        use odf::text::Put;
        let new = (0..v.len()).rev().map(Put::Old).chain([Put::New { href: "../new one.odt".into(), name: "a".into() }]).collect::<Vec<_>>();
        if let Ok(r) = odf::text::arranged(b, &new) {
            let after = odf::text::pieces(&r).expect("a master arranged is read");
            assert!(odf::text::is_master(&r) && after.len() > v.len().min(1), "{v:?} {after:?}");
        }
    }
    let Ok(mut e) = document::edit::Editor::new(c.bytes.clone()) else { return };
    let new = document::edit::Editor::blank().bytes().unwrap_or_default();
    let v = found.iter().enumerate().filter(|x| *x.1).filter_map(|(k, _)| {
        let b = if k % 2 == 0 { new.clone() } else { c.bytes.clone() };
        Some((odf::text::chapter_mark(k), Package::from_bytes(b).ok()?))
    });
    if e.join_documents(v.collect()).is_ok() {
        if let Ok(b) = e.bytes() {
            whole("a master with its chapters", Some(&c.bytes), &b);
        }
    }
}

/// Everything that is done with a chart: draw it, change it and write it.
fn chart(x: &ooxml::xml::Node, part: &[u8]) {
    use ooxml::chart::{book, data, edit, modern, preset, read, write};
    let theme = Default::default();
    let g = read(x, &theme);
    let _ = render::charts::draw_new(&g, 0., 0., 300., 200., &mut Default::default());
    let _ = write::write(&g, None);
    for k in 0..modern::COUNT {
        let mut n = g.clone();
        preset::set_kind(&mut n, preset::COUNT + k);
        let _ = render::charts::draw_new(&n, 0., 0., 300., 200., &mut Default::default());
        let _ = modern::write(&n);
        // One of the other family gets a new part: it is never changed into one of these.
        if g.modern.is_some() {
            let _ = edit::update(part, &n, &theme);
        }
    }
    let t = data::table(&g);
    let _ = book::updated(None, &g, &t, &t);
    for kind in [preset::LINES, preset::RING, preset::BUBBLES] {
        let mut n = g.clone();
        preset::set_kind(&mut n, kind);
        let _ = preset::set_secondary(&mut n, 0, true);
        let t = data::table(&n);
        data::apply(&mut n, &t, data::SHEET);
        let _ = edit::update(part, &n, &theme);
    }
}

/// Whether a sheet names a table, or another part, before its list of them, such as in the text of a
/// cell: nobody reads it there, and it stays when the table goes. The same with a timeline or a slicer
/// that the workbook names out of its extensions.
pub(crate) fn stray_table(xlsx: &[u8]) -> bool {
    let place = |b: &[u8], what: &[u8]| b.windows(what.len()).position(|w| w == what);
    testdir::package::parts(xlsx).is_ok_and(|v| {
        let stray_time = |b: &[u8]| [&b"timelineCacheRef "[..], b"slicerCache "].iter().any(|w| place(b, w).is_some_and(|i| place(b, b"<extLst").is_none_or(|j| i < j)));
        v.iter().any(|(n, b)| n == "xl/workbook.xml" && stray_time(b)) || v.iter().filter(|p| p.0.starts_with("xl/worksheets/sheet")).any(|(_, b)| {
            // Nothing among the cells refers to another part.
            let cells = place(b, b"<sheetData").zip(place(b, b"</sheetData>")).and_then(|(i, j)| b.get(i..j)).unwrap_or_default();
            place(cells, b"r:id=").is_some() || place(b, b"tablePart ").is_some_and(|i| place(b, b"tableParts").is_none_or(|j| i < j))
        })
    })
}
/// Saves an edited workbook, and checks it if the one that was opened was `good`.
#[track_caller]
fn whole_book(e: &mut spreadsheet::edit::Editor, l: &spreadsheet::Workbook, good: bool) {
    if let Ok(b) = e.bytes(l) {
        if good {
            testdir::package::check("an edited XLSX", &b);
        }
    }
}

/// Bytes of a chart that takes long to read.
const BIG_CHART: usize = 2 << 20;
/// Saves with each of the first sheets in front, as whoever changes sheet before saving: the file
/// opens there. Returns the last one. Only small workbooks: each is saved, checked and read three times.
pub(crate) fn fronts(xlsx: &[u8], l: &spreadsheet::Workbook, good: bool) -> Option<Vec<u8>> {
    if l.sheets.iter().map(|h| h.num_cells()).sum::<usize>() > 5_000 {
        return None;
    }
    let mut q = Package::from_bytes(xlsx.to_vec()).ok()?;
    // Nor those with a chart of many points: most of the time would go in reading it.
    let charts: Vec<String> = q.names().filter(|n| n.starts_with("xl/charts/")).map(String::from).collect();
    if charts.iter().any(|n| q.start(n, BIG_CHART + 1).is_some_and(|b| b.len() > BIG_CHART)) {
        return None;
    }
    q.refresh();
    let mut e = spreadsheet::edit::Editor::from_package(q).ok()?;
    let mut l = l.clone();
    let mut last = None;
    for i in (0..l.sheets.len()).filter(|i| !l.sheets[*i].hidden).take(3).collect::<Vec<_>>().into_iter().rev() {
        l.active = i;
        let Ok(b) = e.bytes(&l) else { continue };
        if good {
            testdir::package::check("an XLSX with another sheet in front", &b);
            let again = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b.clone()).expect("a package"), &mut |_| {}).expect("a saved workbook is read again");
            assert_eq!(again.active, i, "it opens on another sheet");
        }
        last = Some(b);
    }
    last
}

/// Its sheets, one alone and some together, go to another workbook and away from it.
fn taken_elsewhere(e: &mut spreadsheet::edit::Editor, l: &spreadsheet::Workbook, good: bool) {
    if l.sheets.iter().map(|h| h.num_cells()).sum::<usize>() > MAX_CELLS {
        return;
    }
    let all: Vec<usize> = (0..l.sheets.len()).filter(|i| l.sheets[*i].loaded && !l.sheets[*i].truncated).take(3).collect();
    let mut q = spreadsheet::blank::template("Other");
    let Ok(mut to) = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}) else { return };
    to.f1904 = l.f1904;
    let Ok(mut other) = spreadsheet::edit::Editor::from_package(q) else { return };
    for which in [&all[..all.len().min(1)], &all[..]] {
        if other.import_sheets(&mut to, 0, l, e, which).is_ok() {
            whole_book(&mut other, &to, good);
            other.undo(&mut to, false);
            whole_book(&mut other, &to, true);
        }
    }
}

/// Answers, changes, resolves and deletes in the comments of the first sheet, and undoes it.
fn talked(e: &mut spreadsheet::edit::Editor, mut l: spreadsheet::Workbook, good: bool) {
    use spreadsheet::threads::Talk;
    let before = e.can().0;
    let cells: Vec<_> = l.sheets.first().map_or(vec![], |h| h.threads.keys().copied().chain([(3, 3)]).take(4).collect());
    for p in cells {
        let there = |l: &spreadsheet::Workbook| l.sheets[0].threads.get(&p).map_or(0, |t| t.said.len());
        let n = there(&l);
        let what = if n > 0 { Talk::Reply("more".into()) } else { Talk::New("new".into()) };
        if e.talk(&mut l, 0, p, "Eva", what).is_ok() {
            assert_eq!(there(&l), n + 1, "what was said is not there");
            let _ = e.talk(&mut l, 0, p, "Eva", Talk::Edit(0, "changed".into()));
            let _ = e.talk(&mut l, 0, p, "Eva", Talk::Done(true));
            if n > 0 {
                let _ = e.talk(&mut l, 0, p, "Eva", Talk::Delete(n));
            }
        }
    }
    if e.can().0 != before {
        whole_book(e, &l, good);
        while e.can().0 != before && e.undo(&mut l, false).is_some() {}
        whole_book(e, &l, good);
    }
}

/// Rows, columns and sheets come and go: the workbook in memory follows its package without reading the
/// cells again, and saving compares them.
fn rows_and_columns(e: &mut spreadsheet::edit::Editor, mut l: spreadsheet::Workbook, good: bool) {
    use spreadsheet::edit::Axis2;
    if l.sheets.iter().map(|h| h.num_cells()).sum::<usize>() > MAX_CELLS {
        return;
    }
    let before = e.can().0;
    let mut any = false;
    for (axis, at, n) in [(Axis2::Rows, 1, 2), (Axis2::Columns, 1, -1), (Axis2::Rows, 2, -1), (Axis2::Columns, 0, 1)] {
        any |= e.insert(&mut l, 0, axis, at, n).is_ok();
    }
    any |= e.copy_sheet(&mut l, 0).is_ok();
    any |= e.move_sheet(&mut l, 0, 1).is_ok();
    any |= e.rename(&mut l, 0, "It's new").is_ok();
    if any {
        // Rows inside rows and the like may be refused, never saved wrong.
        whole_book(e, &l, good);
        while e.can().0 != before && e.undo(&mut l, false).is_some() {}
        whole_book(e, &l, good);
    }
}

/// Goes on recording, accepts or rejects one of each `way` and then rejects the others, with rows
/// that come and go in between, and undoes it all.
fn tracked(e: &mut spreadsheet::edit::Editor, mut l: spreadsheet::Workbook, way: usize, good: bool) {
    use spreadsheet::edit::Axis2;
    let before = e.can().0;
    let all = |l: &spreadsheet::Workbook| l.changes.iter().flat_map(|t| t.list()).map(|c| c.id).collect::<Vec<u32>>();
    let _ = e.record_changes(&mut l, true);
    let _ = (e.insert(&mut l, 0, Axis2::Rows, 1, 2), e.insert(&mut l, 0, Axis2::Columns, 1, -1), e.write(&mut l, 0, vec![(2, 0, "=A1".into())]));
    let ids: Vec<u32> = all(&l).into_iter().step_by(way + 1).collect();
    let _ = e.decide(&mut l, &ids, way == 1);
    whole_book(e, &l, good);
    let ids = all(&l);
    let _ = e.decide(&mut l, &ids, false);
    whole_book(e, &l, good);
    if let Some(Ok(Some(b))) = e.bytes(&l).ok().map(|b| spreadsheet::for_ods(&b)) {
        let _ = odf::sheets::from_xlsx(&b);
    }
    while e.can().0 != before && e.undo(&mut l, false).is_some() {}
}

/// Clicks on the slicers, changes what they filter and removes them.
fn slicers(e: &mut spreadsheet::edit::Editor, mut l: spreadsheet::Workbook, good: bool) {
    for i in 0..l.sheets.len().min(3) {
        let list: Vec<usize> = (0..l.sheets[i].objects.len()).filter(|o| l.slicer(i, *o).is_some()).take(6).collect();
        if list.is_empty() {
            continue;
        }
        for o in &list {
            if let Some(s) = l.slicer(i, *o).cloned() {
                let n = l.slicer_entries(&s).0.len();
                let _ = s.layout(150., 200., n).at(20., 60., s.first, n);
            }
            let _ = e.choose_slicer(&mut l, i, *o, 0, false);
            let _ = e.choose_slicer(&mut l, i, *o, 1, true);
            let _ = e.clear_slicer(&mut l, i, *o);
            for level in spreadsheet::timelines::LEVELS {
                let _ = e.time_level(&mut l, i, *o, level);
                let steps = l.slicer(i, *o).map(|s| s.periods().0).unwrap_or_default();
                if let Some(p) = steps.get(steps.len() / 2) {
                    let _ = e.choose_span(&mut l, i, *o, Some(p.span), level == spreadsheet::timelines::Level::Days);
                }
            }
        }
        let _ = e.insert(&mut l, i, spreadsheet::edit::Axis2::Columns, 1, -1);
        whole_book(e, &l, good);
        for o in list.iter().rev() {
            let _ = e.remove_object(&mut l, i, *o);
        }
        whole_book(e, &l, good);
    }
}

/// Writes in the text of the first shapes, also in those of a group, as over the cells.
fn shape_texts(e: &mut spreadsheet::edit::Editor, l: &mut spreadsheet::Workbook, i: usize) {
    use ooxml::text_edit::{self as text, BodyPos, ParaFormat, TextFormat};
    for k in 0..l.sheets[i].objects.len().min(8) {
        for member in 0..3 {
            let Ok(mut t) = e.take_text(l, i, k, member) else { continue };
            let mut x = t.root.clone();
            let pre = text::pre(&x);
            // Its equations, with one more thing in them.
            for (at, q) in presentation::equation::all_of(&x).into_iter().take(MAX_EACH) {
                let mut row = q.root;
                row.extend(presentation::equation::read_syntax("+ x"));
                presentation::edit::change_in(&mut t, &mut x, at, &row, &pre);
            }
            let end = BodyPos { p: text::para_count(&x).saturating_sub(1), i: usize::MAX };
            text::format_value(&mut t, &mut x, BodyPos::default(), end, &TextFormat::Bold(true), &pre);
            let to = text::write(&mut t, &mut x, BodyPos::default(), "a\nñ", &[], &pre);
            text::split(&mut t, &mut x, to, &pre);
            let now: Vec<_> = spreadsheet::shape_text::lists(&x.to_node()).collect();
            let looks = [ParaFormat::Level(1), ParaFormat::Bullet(1), ParaFormat::Align(3)];
            spreadsheet::shape_text::set_paragraphs(&mut t, &mut x, 0, end.p, &looks, &now, &pre);
            let to = BodyPos { p: 0, i: 1 };
            let new = |s: &str| text::NewParagraph { pieces: vec![(s.into(), vec![TextFormat::Italic(true)], None), ("c".into(), vec![], Some("https://example.org".into()))], changes: vec![(ParaFormat::Bullet(1), (0, 0)), (ParaFormat::Align(1), (0, 1))] };
            text::write_paragraphs(&mut t, &mut x, BodyPos::default(), to, &[new("b"), new("ñ\nñ")], &mut |_| None, &[], &pre);
            assert!(e.put_text(l, i, k, member, &x, &[("rIdLink".into(), "https://example.org".into())]).is_err() || e.take_text(l, i, k, member).is_ok(), "the text of a shape is not there after writing it");
        }
    }
    // All that says "a", at once.
    let Ok(p) = search::Pattern::new("a", Default::default()) else { return };
    let v: Vec<_> = l.find_in_shapes(i, &p, None, 200).into_iter().map(|x| (x, "ñu".to_string())).collect();
    let _ = e.replace_in_shapes(l, i, &v, false, &[TextFormat::Bold(false)]);
}

/// Moves, sizes, orders, copies, groups and separates what is over the cells, with rows and
/// columns through it, and removes it.
fn objects(e: &mut spreadsheet::edit::Editor, mut l: spreadsheet::Workbook, good: bool) {
    use spreadsheet::edit::Axis2;
    use spreadsheet::objects_many::{Hold, Item, Order};
    // Each chart is copied and saved a dozen times: those of many points, that would be all the time
    // there is, go first.
    let mut left = 10_000usize;
    for i in 0..l.sheets.len() {
        for k in (0..l.sheets[i].objects.len()).rev() {
            let spreadsheet::Content::Chart(g) = &l.sheets[i].objects[k].content else { continue };
            match left.checked_sub(g.series().map(|s| s.values.len()).sum()) {
                Some(n) => left = n,
                // One that cannot be removed is in a sheet where nothing can be done.
                None if e.remove_object(&mut l, i, k).is_err() => return,
                None => {}
            }
        }
    }
    for i in 0..l.sheets.len().min(3) {
        let all = |l: &spreadsheet::Workbook| -> Vec<Item> { (0..l.sheets[i].objects.len().min(8)).map(Item::Object).chain((0..l.sheets[i].controls.len().min(3)).map(Item::Control)).collect() };
        let numbers = |l: &spreadsheet::Workbook| -> Vec<usize> { (0..l.sheets[i].objects.len().min(8)).collect() };
        if all(&l).is_empty() {
            continue;
        }
        let to: Vec<_> = all(&l).into_iter().filter_map(|x| l.sheets[i].item_box(x).map(|b| (x, [b[0] + 30., b[1] / 2., b[2] * 1.5, b[3] + 7.]))).collect();
        let _ = e.place_items(&mut l, i, &to);
        for (k, hold) in [Hold::Nothing, Hold::Moves, Hold::Cells].into_iter().enumerate() {
            let some: Vec<usize> = numbers(&l).into_iter().filter(|n| n % 3 == k).collect();
            let _ = e.hold_items(&mut l, i, &some, hold);
        }
        let _ = (e.insert(&mut l, i, Axis2::Rows, 1, 3), e.insert(&mut l, i, Axis2::Columns, 1, -1));
        shape_texts(e, &mut l, i);
        let _ = e.order_items(&mut l, i, &[0], Order::Front);
        let items = all(&l);
        let _ = e.duplicate_items(&mut l, i, &items, (16., 16.));
        whole_book(e, &l, good);
        let join: Vec<usize> = numbers(&l).into_iter().filter(|k| l.can_join(i, *k)).collect();
        let _ = e.group_items(&mut l, i, &join);
        let items = all(&l);
        let _ = e.loose_group(&l, i, &items);
        let copied = e.copy_items(&l, i, &items);
        let _ = e.paste_items(&mut l, i, (5., 5.), &copied, true, "Data");
        whole_book(e, &l, good);
        let groups: Vec<usize> = numbers(&l).into_iter().filter(|k| l.is_group(i, *k)).collect();
        let _ = e.ungroup_items(&mut l, i, &groups);
        whole_book(e, &l, good);
        let items = all(&l);
        let _ = e.remove_items(&mut l, i, &items);
        whole_book(e, &l, good);
    }
}

/// Refreshes the pivot tables, changes their forms, their style and the groups of their fields, and
/// undoes it.
fn pivots(e: &mut spreadsheet::edit::Editor, mut l: spreadsheet::Workbook, good: bool) {
    for i in 0..l.sheets.len().min(3) {
        for k in 0..l.sheets[i].pivots().len().min(3) {
            let Ok(d) = e.read_pivot(&l, i, k) else { continue };
            let _ = e.refresh_pivot(&mut l, i, k);
            whole_book(e, &l, good);
            let mut n = d.clone();
            for field in d.rows.iter().chain(&d.columns).take(4) {
                n.order.insert(*field, spreadsheet::pivot::Order { descending: field % 2 == 0, by: (field % 3 > 0).then_some(0) });
                n.top.insert(*field, spreadsheet::pivot::Top { count: 2, smallest: field % 2 == 1, by: 0 });
            }
            n.values.iter_mut().zip([1, 2, 3, 0]).for_each(|(v, s)| v.show = spreadsheet::pivot::Show::ALL[s]);
            let _ = e.change_pivot(&mut l, i, k, &n);
            whole_book(e, &l, good);
            for (j, shape) in spreadsheet::pivot::Shape::ALL.into_iter().enumerate() {
                let mut n = d.clone();
                n.each_form(|f| (f.shape, f.top, f.repeat, f.blank) = (shape, !f.top, !f.repeat, !f.blank));
                if let Some(f) = d.rows.first().filter(|_| j == 1) {
                    n.set_form(*f, spreadsheet::pivot::Form { subtotal: false, ..d.form });
                }
                n.style.paint = (j == 0).then(|| ("Propio".into(), 0x336699));
                let _ = e.change_pivot(&mut l, i, k, &n);
                whole_book(e, &l, good);
            }
            let _ = e.style_pivot(&mut l, i, k, &Default::default());
            // The names of the values at each place, with some names and subtotals of their own.
            for j in 0..4 {
                let mut n = d.clone();
                n.values.push(spreadsheet::pivot::Data::new(j, spreadsheet::pivot::Function::Count));
                n.place_values(j % 2 == 0, j / 2);
                if let Some(f) = d.rows.first() {
                    n.names.insert(*f, format!("Nombre {j}"));
                    n.subtotals.insert(*f, spreadsheet::pivot::Function::all().skip(j).step_by(3).collect());
                }
                let _ = e.change_pivot(&mut l, i, k, &n);
                whole_book(e, &l, good);
            }
            // Written over it: names, or nothing.
            if let Some(r) = l.sheets[i].pivots().get(k).copied() {
                for (j, c) in (r.c0..=r.c1).take(3).enumerate() {
                    for f in (r.f0.saturating_sub(2)..=r.f1).take(6) {
                        let _ = e.write(&mut l, i, vec![(f, c, format!("Nombre {j} {f}"))]);
                    }
                }
                whole_book(e, &l, good);
            }
            let mut n = d.clone();
            let names = spreadsheet::pivot::fields(&l, &d);
            let quoted = |k: usize| names.get(k).map_or("1".into(), |n| format!("'{}'", n.replace('\'', "''")));
            let made = n.set_calculated(&l, None, "Nuevo campo", &format!("={}/(1+{})", quoted(0), quoted(names.len() - 1)), ooxml::regional::current());
            if let Ok(f) = made {
                n.values.push(spreadsheet::pivot::Data::new(f, spreadsheet::pivot::Function::Sum));
                let _ = e.change_pivot(&mut l, i, k, &n);
                whole_book(e, &l, good);
            }
            for f in 0..names.len().min(40) {
                let _ = d.calculated_text(&l, f, ooxml::regional::current());
            }
            for field in 0..names.len().min(6) {
                let mut n = d.clone();
                n.ungroup(&l, field);
                let _ = e.change_pivot(&mut l, i, k, &n);
                let column = n.column(field);
                let done = match n.groupable(&l, column) {
                    Some((true, ..)) => n.group_dates(&l, column, &ooxml::groups::UNITS.iter().map(|u| u.0).skip(field % 3).step_by(2).collect(), None, None, 1.),
                    Some((false, min, max)) => n.group_numbers(&l, column, None, None, (max - min) / 7.),
                    None => continue,
                };
                if done.is_ok() {
                    let _ = e.change_pivot(&mut l, i, k, &n);
                    whole_book(e, &l, good);
                }
            }
            while e.undo(&mut l, false).is_some() {}
            whole_book(e, &l, good);
        }
    }
}

/// Cells of a workbook that is only read.
const MAX_CELLS: usize = 1 << 19;
/// Controls of a workbook that is changed: each change goes through all of them, and there are many.
const MAX_CONTROLS: usize = 1000;

fn sheets(b: &[u8]) -> bool {
    let xlsx = match odf::kind(b) {
        Some(odf::Kind::Sheet) => match odf::sheets::to_xlsx(b) {
            Ok(c) => {
                whole("ODS to XLSX", Some(b), &c.bytes);
                c.bytes
            }
            Err(_) => return false,
        },
        _ => b.to_vec(),
    };
    let Ok(mut q) = Package::from_bytes(xlsx.clone()) else { return false };
    let Ok(l) = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}) else { return false };
    for h in l.sheets.iter().take(MAX_EACH) {
        for f in 0..h.used.0.min(50) {
            for c in 0..h.used.1.min(30) {
                let _ = l.visible(h, f, c);
            }
        }
    }
    // The lists of the cells that have one, as when they are dropped down.
    for h in l.sheets.iter().take(MAX_EACH) {
        for v in h.validations.iter().take(MAX_EACH) {
            for r in v.ranges.iter().take(2) {
                for at in [(r.f0, r.c0), (r.f1, r.c1)] {
                    let _ = v.options(&l, h, at);
                }
            }
        }
    }
    // A million rows with a formula take a second for each of the things done below: it is not
    // what is looked for here.
    if l.sheets.iter().map(|h| h.num_cells()).sum::<usize>() > MAX_CELLS {
        return true;
    }
    let good = testdir::package::problems(&xlsx).is_empty() && !stray_table(&xlsx);
    // Saving: styles and panes are written back from what was read.
    if let Ok(q) = Package::from_bytes(xlsx.clone()) {
        if let Ok(mut e) = spreadsheet::edit::Editor::from_package(q) {
            whole_book(&mut e, &l, good);
            slicers(&mut e, l.clone(), good);
        }
    }
    fronts(&xlsx, &l, good);
    // Each change is written and checked: a few bytes may be a million rows.
    // And a chart of half a MB takes no time by itself, but it does in each of those changes.
    let small = |mut q: Package| {
        let charts = q.names().filter(|n| n.starts_with("xl/charts/")).map(str::to_string).collect::<Vec<_>>();
        let charts = charts.iter().filter_map(|n| Some(q.part(n).ok()?.len())).sum::<usize>();
        (charts < 1 << 18 && q.part("xl/worksheets/sheet1.xml").is_ok_and(|b| b.len() < 1 << 20)).then_some(q)
    };
    if let Some(mut e) = Package::from_bytes(xlsx.clone()).ok().and_then(small).and_then(|q| spreadsheet::edit::Editor::from_package(q).ok()) {
        talked(&mut e, l.clone(), good);
        rows_and_columns(&mut e, l.clone(), good);
        taken_elsewhere(&mut e, &l, good);
    }
    if l.sheets.iter().any(|h| !h.objects.is_empty()) {
        if let Some(mut e) = Package::from_bytes(xlsx.clone()).ok().and_then(|q| spreadsheet::edit::Editor::from_package(q).ok()) {
            objects(&mut e, l.clone(), good);
        }
    }
    // A click on each control, and all of them saved.
    if (1..=MAX_CONTROLS).contains(&l.sheets.iter().map(|h| h.controls.len()).sum::<usize>()) {
        if let Some(mut e) = Package::from_bytes(xlsx.clone()).ok().and_then(|q| spreadsheet::edit::Editor::from_package(q).ok()) {
            let mut l = l.clone();
            for i in 0..l.sheets.len().min(MAX_EACH) {
                for (k, c) in l.sheets[i].controls.clone().iter().enumerate().take(20) {
                    let _ = (spreadsheet::controls::place(&l.sheets[i], c), l.control_items(i, c, l.control_choice(i, c), 20), l.control_number(i, c));
                    let _ = e.press_control(&mut l, i, k);
                    let _ = e.set_control(&mut l, i, k, k as i64);
                }
            }
            let _ = e.bytes(&l);
            // Rows and columns through them, their sheet with another name, and one more, changed
            // and removed.
            for i in 0..l.sheets.len().min(MAX_EACH) {
                use spreadsheet::edit::Axis2;
                let _ = (e.insert(&mut l, i, Axis2::Rows, 2, 3), e.insert(&mut l, i, Axis2::Columns, 1, -1), e.insert(&mut l, i, Axis2::Rows, 1, -2));
                let _ = e.rename(&mut l, i, &format!("Otra {i}"));
                let kinds = spreadsheet::controls::KINDS;
                let mut c = spreadsheet::controls::Control { kind: kinds[i % kinds.len()], link: "$A$1".into(), text: "<a> &".into(), anchor: [0, 1, 2, 3, 2, 1, 5, 3], ..Default::default() };
                if let Ok(k) = e.insert_control(&mut l, i, c.clone()) {
                    c.source = "$B$1:$B$9".into();
                    let _ = (e.change_control(&mut l, i, k, &c), e.remove_control(&mut l, i, 0));
                }
            }
            if let Ok(b) = e.bytes(&l) {
                let _ = Package::from_bytes(b).ok().map(|mut q| spreadsheet::Workbook::from_package(&mut q, &mut |_| {}));
            }
        }
    }
    // The links to other workbooks: as if they led to this one, somewhere else, and broken.
    if !l.books.is_empty() {
        if let Some(mut e) = Package::from_bytes(xlsx.clone()).ok().and_then(|q| spreadsheet::edit::Editor::from_package(q).ok()) {
            let mut l = l.clone();
            let _ = (l.far_uses(), l.far_waiting());
            for k in 0..l.books.list.len().min(MAX_EACH) {
                let _ = l.books.path_text(k);
                if let Ok(t) = l.asked_of(k).take(&l) {
                    let _ = e.update_books(&mut l, vec![(k, (k == 1).then(|| "/x/y.xlsx".into()), t)]);
                }
            }
            e.place_books(&mut l, std::path::Path::new("/a/b"));
            let _ = e.bytes(&l);
            let _ = e.break_book(&mut l, 0);
            let _ = e.bytes(&l);
        }
    }
    if l.changes.is_some() {
        // A sheet that is somewhere else in the workbook stays there when it is removed.
        let named = Package::from_bytes(xlsx.clone()).ok().and_then(|mut q| q.part("xl/workbook.xml").ok()).map_or(0, |b| String::from_utf8_lossy(&b).matches("<sheet ").count());
        let good = good && named == l.sheets.len();
        for way in 0..3 {
            if let Some(mut e) = Package::from_bytes(xlsx.clone()).ok().and_then(|q| spreadsheet::edit::Editor::from_package(q).ok()) {
                tracked(&mut e, l.clone(), way, good);
            }
        }
    }
    if l.sheets.iter().any(|h| !h.pivots().is_empty()) {
        if let Some(mut e) = Package::from_bytes(xlsx.clone()).ok().and_then(|q| spreadsheet::edit::Editor::from_package(q).ok()) {
            pivots(&mut e, l.clone(), good);
        }
    }
    // The tables, as Table Design and their filter buttons change them.
    if l.sheets.iter().any(|h| !h.tables.is_empty()) {
        if let Some(mut e) = Package::from_bytes(xlsx.clone()).ok().and_then(|q| spreadsheet::edit::Editor::from_package(q).ok()) {
            let mut l = l.clone();
            for i in 0..l.sheets.len().min(MAX_EACH) {
                let tables: Vec<_> = l.sheets[i].tables.iter().take(4).cloned().collect();
                for (k, t) in tables.iter().enumerate() {
                    let _ = l.table_filter_options(&l.sheets[i], k, t.range.c0);
                    let s = spreadsheet::TableSettings::of(t);
                    let _ = e.set_table(&mut l, i, k, &spreadsheet::TableSettings { totals: !s.totals, filter_buttons: !s.filter_buttons, ..s });
                }
                if !tables.is_empty() {
                    let _ = e.table_to_range(&mut l, i, 0);
                }
            }
            whole_book(&mut e, &l, good);
        }
    }
    if let Ok(c) = odf::sheets::from_xlsx(&xlsx) {
        // An object that was broken in the ODS is kept as it came, and goes back so: that, and
        // nothing else that is wrong in what it has inside.
        let said = |p: &str| p.split_once(": ").map_or(String::new(), |x| x.1.to_string());
        let known = || {
            let before: Vec<String> = testdir::package::problems(b).iter().map(|p| said(p)).collect();
            let v = testdir::package::problems(&c.bytes);
            // Of a ZIP with a part that cannot be read no more than that is said.
            let unread = testdir::package::parts(b).is_err();
            // So does a chart that nobody changed, with the styles that it said wrong.
            let kept = |p: &str| p.starts_with("Embedded ") || p.starts_with("Chart ") && p.contains(" style");
            !v.is_empty() && v.iter().all(|p| kept(p) && (unread || before.contains(&said(p))))
        };
        if odf::kind(b).is_none() || !known() {
            whole("XLSX to ODS", Some(&xlsx), &c.bytes);
        }
    }
    true
}

/// Fills in the first fields of a form, all at once and as whoever writes in them would.
/// A slide or page taken to another file twice, which is then saved and opened.
fn taken_to_another(from: &mut presentation::edit::Editor, good: bool) {
    let mut e = presentation::edit::Editor::blank();
    e.own_sizes = true;
    if e.import_slides(from, &[0], 1, true).is_err() {
        return;
    }
    let _ = e.import_slides(from, &[0], 2, true);
    // And what is different from the file, brought here: all of it, or every other one.
    if from.num() <= MAX_EACH {
        if let Ok(c) = e.compare(from, &|| false) {
            let all: Vec<usize> = (0..c.rows.len()).filter(|k| good || k % 2 == 0).collect();
            if e.bring(from, &c, &all, good).is_ok() && all.len() == c.rows.len() {
                assert_eq!(e.num(), from.num(), "all the differences brought leave other slides");
            }
        }
    }
    let n = e.num();
    if let Ok(b) = e.bytes() {
        if good {
            testdir::package::check("slides taken to another file", &b);
        }
        let again = presentation::edit::Editor::new(b).expect("a file with slides of another cannot be opened");
        assert_eq!(again.num(), n);
    }
}

fn fill_form(b: &[u8], password: Option<&str>) {
    use pdf_import::forms::{self, Kind, Value};
    let Ok(form) = forms::read(b, password) else { return };
    let changes: Vec<(u32, Value)> = form.fields.iter().filter(|f| !f.read_only).take(MAX_EACH).map(|f| (f.id, match &f.kind {
        Kind::Text { most, .. } => Value::Text("Ada (ñ) Ω".chars().take(most.unwrap_or(9)).collect()),
        Kind::Check => Value::On(f.value != Value::On(true)),
        Kind::Radio { options, .. } | Kind::List { options, .. } => Value::Chosen(options.iter().enumerate().last().map(|x| x.0).into_iter().collect()),
    })).collect();
    let shapes = |s: &str, _: pdf_import::field_look::Face| Some((s.chars().count() as f64 / 2., "0 0 m 0.4 0 l 0.4 0.7 l h\n".to_string()));
    if let Ok(out) = forms::fill(b, password, &changes, &shapes) {
        assert!(out.starts_with(b), "filling in a form changed the file it had");
        assert!(!form.forbidden, "filling in a form that may not be");
        // Comparing is reading it all twice: only the small ones.
        if b.len() < 1 << 16 {
            if let Err(e) = pdf_import::check_kept(b, &out, password) {
                panic!("filling in a form: {e}");
            }
            let _ = pdf_import::signed::unseen(&out, None);
        }
        // What was filled in can be filled in again.
        assert!(forms::fill(&out, password, &changes, &shapes).is_ok(), "a form that was filled in cannot be again");
    }
}

/// A slide going into another one, in either order, whatever the file says.
fn morph(e: &mut presentation::edit::Editor, f: &mut render::Fonts, seed: usize) {
    use presentation::transition::By;
    let last = e.num().min(MAX_EACH).saturating_sub(1);
    let (Ok(a), Ok(b)) = (e.morph_side(0, f), e.morph_side(last, f)) else { return };
    let mut painter = render::Painter::default();
    let mut px = vec![0; 160 * 90];
    for (a, b, by) in [(&a, &b, By::ALL[seed % 3].0), (&b, &a, By::Object)] {
        let Some(mut m) = presentation::morph::Morph::new(a, b, by, (160, 90), &mut painter) else { continue };
        for k in [0., 0.3, 0.8, 1.] {
            m.draw(&mut render::Canvas::new(&mut px, 160, 90), k, &mut painter);
        }
    }
}
