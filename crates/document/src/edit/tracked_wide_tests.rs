//! The same as `tracked_tests`, with documents in as many pieces as those of Word and with
//! everything that people do: accepting all is having edited without tracking, rejecting all is the
//! document of before, and the cursor is where it would be.
use super::*;

pub(super) fn r(t: &str) -> String {
    format!("<w:r w:rsidR=\"00A1\"><w:t xml:space=\"preserve\">{t}</w:t></w:r>")
}
/// With some properties.
pub(super) fn rr(pr: &str, t: &str) -> String {
    format!("<w:r w:rsidRPr=\"00B2\"><w:rPr>{pr}</w:rPr><w:t xml:space=\"preserve\">{t}</w:t></w:r>")
}
pub(super) fn p(t: &str) -> String {
    format!("<w:p>{t}</w:p>")
}
pub(super) fn pp(pr: &str, t: &str) -> String {
    format!("<w:p><w:pPr>{pr}</w:pPr>{t}</w:p>")
}
pub(super) fn by(kind: &str, who: &str, t: &str) -> String {
    let t = if matches!(kind, "del" | "moveFrom") { t.replace("<w:t ", "<w:delText ").replace("</w:t>", "</w:delText>") } else { t.to_string() };
    format!("<w:{kind} w:id=\"90\" w:author=\"{who}\" w:date=\"2026-01-02T03:04:05Z\">{t}</w:{kind}>")
}
pub(super) fn cell(pr: &str, t: &str) -> String {
    format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/>{pr}</w:tcPr>{t}</w:tc>")
}
pub(super) fn table(cols: usize, rows: &[String]) -> String {
    format!("<w:tbl><w:tblPr/><w:tblGrid>{}</w:tblGrid>{}</w:tbl>", "<w:gridCol w:w=\"2000\"/>".repeat(cols), rows.iter().map(|r| if r.starts_with("<w:tr") { r.clone() } else { format!("<w:tr>{r}</w:tr>") }).collect::<String>())
}
pub(super) fn field(instr: &str, result: &str) -> String {
    let c = |k: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>");
    format!("{}<w:r><w:instrText xml:space=\"preserve\"> {instr} </w:instrText></w:r>{}{result}{}", c("begin"), c("separate"), c("end"))
}
fn picture() -> String {
    const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
    format!("<w:r><w:drawing><wp:inline xmlns:wp=\"{D}/wordprocessingDrawing\"><wp:extent cx=\"127000\" cy=\"127000\"/><wp:docPr id=\"5\" name=\"i\"/><a:graphic xmlns:a=\"{D}/main\"><a:graphicData uri=\"{D}/picture\"><pic:pic xmlns:pic=\"{D}/picture\"><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"i\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rId90\"/></pic:blipFill><pic:spPr/></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>")
}
/// Without what only old programs read, that goes once the box is changed.
pub(super) fn only_box(t: &str) -> String {
    let x = text_box(t);
    let (a, b) = (x.find("<w:drawing>").unwrap(), x.find("</w:drawing>").unwrap());
    format!("<w:r>{}</w:drawing></w:r>", &x[a..b])
}
pub(super) fn text_box(t: &str) -> String {
    const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
    format!("<w:r><mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"wps\"><w:drawing><wp:inline xmlns:wp=\"{D}/wordprocessingDrawing\"><wp:extent cx=\"1270000\" cy=\"635000\"/><wp:docPr id=\"6\" name=\"c\" descr=\"alt\"/><a:graphic xmlns:a=\"{D}/main\"><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:spPr><a:prstGeom prst=\"rect\"/></wps:spPr><wps:txbx><w:txbxContent>{t}</w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r>")
}
pub(super) const NOTE: &str = "<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:footnoteReference w:id=\"2\"/></w:r>";
const PROOF: &str = "<w:proofErr w:type=\"spellStart\"/>";
const C0: [&str; 2] = ["<w:commentRangeStart w:id=\"0\"/>", "<w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r>"];
const B0: [&str; 2] = ["<w:bookmarkStart w:id=\"70\" w:name=\"sitio\"/>", "<w:bookmarkEnd w:id=\"70\"/>"];
/// Who edits.
pub(super) const ME: &str = "Yo";

/// Each kind of document, small enough to go over all of its places.
pub(super) fn bodies() -> Vec<(&'static str, String)> {
    let old = "w:id=\"91\" w:author=\"Ana\" w:date=\"2026-01-02T03:04:05Z\"";
    let two = |a: &str, b: &str| format!("{}{}", cell("", &p(&r(a))), cell("", &p(&r(b))));
    vec![
        ("word in pieces", format!("{}{}", p(&format!("{}{PROOF}{}{}{}", r("ab"), rr("<w:lang w:val=\"en-US\"/>", "a"), rr("<w:b/>", "b c"), r("d"))), p(&r("ab")))),
        ("link", p(&format!("{}<w:hyperlink w:anchor=\"x\">{}{}</w:hyperlink>{}", r("a"), rr("<w:u w:val=\"single\"/>", "b"), rr("<w:u w:val=\"single\"/><w:i/>", "c"), r("d")))),
        ("simple field", format!("{}{}", p(&format!("{}<w:fldSimple w:instr=\" AUTHOR \">{}</w:fldSimple>{}", r("a"), r("bc"), r("d"))), p(&r("e")))),
        ("field", format!("{}{}", p(&format!("{}{}{}", r("a"), field("REF sitio", &format!("{}{}", r("b"), rr("<w:b/>", "c"))), r("d"))), p(&field("PAGE", &r("1"))))),
        ("control", format!("{}<w:sdt><w:sdtPr><w:id w:val=\"8\"/></w:sdtPr><w:sdtContent>{}{}</w:sdtContent></w:sdt>{}", p(&format!("{}<w:sdt><w:sdtPr><w:id w:val=\"7\"/></w:sdtPr><w:sdtContent>{}{}</w:sdtContent></w:sdt>{}", r("a"), r("b"), rr("<w:b/>", "c"), r("d"))), p(&r("s")), p(&r("t")), p(&r("e")))),
        ("note", format!("{}{}", p(&format!("{}{NOTE}{}", r("ab"), r("c"))), p(&r("de")))),
        ("comment and bookmark over two", format!("{}{}{}", p(&format!("{}{}{}{}", r("a"), C0[0], B0[0], r("bc"))), p(&format!("{}{}{}{}", r("d"), B0[1], C0[1], r("e"))), p(&r("f")))),
        ("comment and bookmark in a word", format!("{}{}", p(&format!("{}{}{}{}{}{}", r("a"), C0[0], r("b"), C0[1], r("c"), format!("{}{}{}{}", B0[0], r("d"), B0[1], r("e"))),), p(&r("f")))),
        ("drop cap", format!("{}{}{}", pp("<w:keepNext/><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/><w:spacing w:line=\"800\" w:lineRule=\"exact\"/>", &rr("<w:sz w:val=\"90\"/>", "A")), p(&r("bc")), p(&r("d")))),
        ("text box", format!("{}{}", p(&format!("{}{}{}", r("a"), text_box(&p(&r("xy"))), r("b"))), p(&r("c")))),
        ("merged cells", format!("{}{}{}", p(&r("a")), table(3, &[
            format!("{}{}", cell("<w:gridSpan w:val=\"2\"/>", &p(&r("b"))), cell("<w:vMerge w:val=\"restart\"/>", &p(&r("c")))),
            format!("{}{}{}", cell("", &p(&r("d"))), cell("", &format!("{}{}", p(&r("e")), p(&r("f")))), cell("<w:vMerge/>", "<w:p/>")),
        ]), p(&r("g")))),
        ("lists", format!("{}{}{}", pp("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>", &r("a")), pp("<w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"1\"/></w:numPr>", &r("bc")), p(&r("d")))),
        ("sections", format!("{}{}{}", p(&r("a")), pp("<w:jc w:val=\"center\"/><w:sectPr><w:cols w:num=\"2\"/></w:sectPr>", &r("bc")), p(&r("d")))),
        ("empty ones", format!("<w:p/>{}{}<w:p/>", p(&r("a")), pp("<w:jc w:val=\"right\"/><w:rPr><w:b/></w:rPr>", ""))),
        ("text of others", format!("{}{}", p(&format!("{}{}{}{}{}", r("a"), by("ins", "Ana", &r("bc")), by("del", "Ana", &r("de")), r("f"), by("ins", "Ana", &by("del", "Luis", &r("g"))))), p(&r("h")))),
        ("own changes", format!("{}{}", p(&format!("{}{}{}{}", r("a"), by("ins", ME, &r("bc")), by("del", ME, &r("de")), r("f"))), p(&r("g")))),
        ("move", format!("{}{}{}", p(&format!("{}<w:moveFromRangeStart w:id=\"80\" w:name=\"m1\" w:author=\"Ana\"/>{}<w:moveFromRangeEnd w:id=\"80\"/>", r("a"), by("moveFrom", "Ana", &r("bc")))), p(&r("d")), p(&format!("{}<w:moveToRangeStart w:id=\"81\" w:name=\"m1\" w:author=\"Ana\"/>{}<w:moveToRangeEnd w:id=\"81\"/>", r("e"), by("moveTo", "Ana", &r("bc")))))),
        ("formats of others", format!("{}{}", pp(&format!("<w:jc w:val=\"center\"/><w:pPrChange {old}><w:pPr><w:jc w:val=\"right\"/></w:pPr></w:pPrChange>"), &format!("{}{}", r("a"), rr(&format!("<w:b/><w:rPrChange {old}><w:rPr><w:i/></w:rPr></w:rPrChange>"), "bc"))), p(&r("d")))),
        ("rows of others", format!("{}{}{}", p(&r("a")), table(2, &[
            two("b", "c"),
            format!("<w:tr><w:trPr>{}</w:trPr>{}{}</w:tr>", by("ins", "Ana", ""), cell("", &pp(&format!("<w:rPr>{}</w:rPr>", by("ins", "Ana", "")), &by("ins", "Ana", &r("d")))), cell("", "<w:p/>")),
            format!("<w:tr><w:trPr>{}</w:trPr>{}{}</w:tr>", by("del", "Ana", ""), cell("", &p(&by("del", "Ana", &r("e")))), cell("", &p(&by("del", "Ana", &r("f"))))),
        ]), p(&r("g")))),
        ("marks of others", format!("{}{}{}{}", pp(&format!("<w:jc w:val=\"center\"/><w:rPr>{}</w:rPr>", by("ins", "Ana", "")), &r("a")), pp(&format!("<w:rPr>{}</w:rPr>", by("del", "Ana", "")), &r("b")), pp("<w:jc w:val=\"right\"/>", &r("c")), pp(&format!("<w:rPr>{}</w:rPr>", by("ins", ME, "")), &r("d"))) + &p(&r("e"))),
        ("headings", format!("{}{}", pp("<w:pStyle w:val=\"H1\"/>", &r("ab")), pp("<w:pStyle w:val=\"H1\"/><w:jc w:val=\"center\"/>", &format!("{}{}", r("c"), rr("<w:b w:val=\"0\"/>", "d"))))),
        ("signs", format!("{}{}", p(&format!("{}<w:r><w:tab/><w:t>b</w:t><w:br/><w:t>c</w:t><w:noBreakHyphen/></w:r><w:r><w:br w:type=\"page\"/></w:r>{}", r("ñ"), r("d"))), p(&format!("{}{}", r("e"), picture())))),
        ("table in a table", format!("{}{}", table(2, &[format!("{}{}", cell("", &p(&r("a"))), cell("", &format!("{}{}{}", p(&r("b")), table(1, &[cell("", &p(&r("c")))]), p(&r("d"))))), two("e", "f")]), p(&r("g")))),
        ("tables together", format!("{}{}{}<w:p/>", table(1, &[cell("", &p(&r("a")))]), p(""), table(1, &[cell("", &p(&r("b")))]))),
        ("words", format!("{}{}{}", p(&format!("{}{}{}", r("the "), rr("<w:i/>", "ab"), r(" ab"))), p(&r("z\u{f1} ab")), p(&r("a")))),
    ]
}

/// The document with a comment, a note, styles and a list.
pub(super) fn bytes_of(body: &str) -> Vec<u8> {
    const M: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"{M}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    q.set("word/styles.xml", format!("<w:styles xmlns:w=\"{M}\"><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"H1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/></w:rPr></w:style><w:style w:type=\"character\" w:styleId=\"Strong\"><w:name w:val=\"Strong\"/><w:rPr><w:b/></w:rPr></w:style></w:styles>").into_bytes());
    const T: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let mut add = |name: &str, kind: &str, x: String| {
        ooxml::parts::add_part(&mut q, "word/document.xml", &format!("word/{name}.xml"), x.into_bytes(), kind, &format!("{T}.{kind}+xml")).unwrap();
    };
    add("numbering", "numbering", format!("<w:numbering xmlns:w=\"{M}\"><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl><w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"lowerLetter\"/><w:lvlText w:val=\"%2)\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>"));
    if body.contains("commentReference") {
        add("comments", "comments", format!("<w:comments xmlns:w=\"{M}\"><w:comment w:id=\"0\" w:author=\"Ana\"><w:p><w:r><w:t>nota</w:t></w:r></w:p></w:comment></w:comments>"));
    }
    if body.contains("footnoteReference") {
        add("footnotes", "footnotes", format!("<w:footnotes xmlns:w=\"{M}\"><w:footnote w:id=\"2\"><w:p><w:r><w:footnoteRef/></w:r>{}</w:p></w:footnote></w:footnotes>", r("n")));
    }
    q.write().unwrap()
}
pub(super) fn open(b: &[u8]) -> Editor {
    let mut e = Editor::new(b.to_vec()).unwrap();
    e.author = ME.into();
    e
}

/// How much is looked at of a document.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub(super) enum Level {
    /// The text, with its fields, pictures and notes, and in which paragraph, cell and table it is.
    Text,
    /// The format of the letters, the links and the controls.
    Letters,
    /// The format of the paragraphs and of the tables.
    Paragraphs,
    /// Comments and bookmarks.
    Marks,
}
fn plain_xml(e: &Elem) -> String {
    fn go(e: &Elem, o: &mut String) {
        let mut a: Vec<_> = e.list().into_iter().filter(|a| !a.0.contains("rsid") && !a.0.starts_with("xmlns")).collect();
        a.sort();
        *o += &format!("<{}{}", e.local(), a.iter().map(|(k, v)| format!(" {}={v}", k.rsplit(':').next().unwrap())).collect::<String>());
        let v: Vec<&Elem> = e.elems().filter(|x| !x.local().ends_with("Change")).collect();
        if !v.is_empty() {
            *o += ">";
            v.iter().for_each(|x| go(x, o));
        }
        *o += "/>";
    }
    let mut o = String::new();
    go(e, &mut o);
    o
}
/// The properties, without what only says what changed.
fn properties(e: Option<&Elem>, but: &[&str]) -> String {
    let mut v: Vec<String> = e.into_iter().flat_map(|e| e.elems()).filter(|x| !x.local().ends_with("Change") && !but.contains(&x.local())).map(plain_xml).collect();
    v.sort();
    v.concat()
}
struct Canon<'a> {
    level: Level,
    /// Without where the fields, the links and the controls begin and end.
    loose: bool,
    names: HashMap<String, String>,
    out: Vec<String>,
    now: String,
    look: String,
    notes: HashMap<(bool, String), &'a Elem>,
}
impl<'a> Canon<'a> {
    fn say(&mut self, look: &str, t: &str) {
        // Neither a break nor a picture has a letter to see the format of. Of an empty run, nothing.
        let look = if t.starts_with("<br") { &self.look.clone() } else { look };
        if t.is_empty() {
            return;
        }
        if self.level >= Level::Letters && self.look != look {
            self.look = look.into();
            self.now += &format!("{{{look}}}");
        }
        self.now += t;
    }
    fn blocks(&mut self, e: &'a Elem) {
        for x in e.elems() {
            match x.local() {
                "p" => self.paragraph(x),
                "tbl" => {
                    let pr = if self.level >= Level::Paragraphs { properties(x.child("tblPr"), &[]) + &properties(x.child("tblGrid"), &[]) } else { String::new() };
                    self.out.push(format!("[{pr}"));
                    for r in x.elems().filter(|r| !matches!(r.local(), "tblPr" | "tblGrid")) {
                        self.out.push(format!("row {}", if self.level >= Level::Paragraphs { properties(r.child("trPr"), &["ins", "del"]) } else { String::new() }));
                        self.cells(r);
                    }
                    self.out.push("]".into());
                }
                "sectPr" => self.out.push(if self.level >= Level::Paragraphs { plain_xml(x) } else { String::new() }),
                "sdt" => {
                    self.out.push("(".into());
                    x.child("sdtContent").into_iter().for_each(|c| self.blocks(c));
                    self.out.push(")".into());
                }
                _ => {
                    self.inline(x, "");
                    let s = std::mem::take(&mut self.now);
                    if !s.is_empty() {
                        self.out.push(format!("loose {s}"));
                    }
                }
            }
        }
    }
    fn cells(&mut self, r: &'a Elem) {
        for c in r.elems() {
            if c.is("tc") {
                self.out.push(format!("cell {}", if self.level >= Level::Paragraphs { properties(c.child("tcPr"), &[]) } else { String::new() }));
                self.blocks(c);
            } else if !c.local().ends_with("Pr") {
                self.cells(c);
            }
        }
    }
    fn paragraph(&mut self, x: &'a Elem) {
        let (now, look) = (std::mem::take(&mut self.now), std::mem::take(&mut self.look));
        for y in x.elems().filter(|y| !y.is("pPr")) {
            self.inline(y, "");
        }
        let q = x.child("pPr");
        let mut s = format!("P {}", self.now);
        if self.level >= Level::Paragraphs {
            s += &format!(" | {}", properties(q, &["rPr"]));
        } else if q.is_some_and(|q| q.child("sectPr").is_some()) {
            s += " | section";
        }
        self.out.push(s);
        (self.now, self.look) = (now, look);
    }
    fn inline(&mut self, x: &'a Elem, _within: &str) {
        match x.local() {
            "r" => {
                let look = properties(x.child("rPr"), &[]);
                for y in x.elems().filter(|y| !y.is("rPr")) {
                    match y.local() {
                        "t" => self.say(&look, &y.text()),
                        "delText" => self.say(&look, &format!("~{}~", y.text())),
                        "lastRenderedPageBreak" => {}
                        "commentReference" => {
                            if self.level >= Level::Marks {
                                let n = self.name(y);
                                self.now += &format!("<sign {n}>");
                            }
                        }
                        "footnoteReference" | "endnoteReference" => {
                            let k = (y.is("endnoteReference"), y.attr("id").unwrap_or_default());
                            let mut n = Canon { level: Level::Text, loose: self.loose, names: HashMap::new(), out: vec![], now: String::new(), look: String::new(), notes: HashMap::new() };
                            self.notes.get(&k).into_iter().for_each(|e| n.blocks(e));
                            self.say(&look, &format!("<note {}>", n.out.join("/")));
                        }
                        "fldChar" => {
                            let k = y.attr("fldCharType").unwrap_or_default();
                            if !self.loose {
                                self.now += &format!("<{k}>");
                            }
                        }
                        "instrText" | "delInstrText" if self.loose => {}
                        "instrText" | "delInstrText" => self.now += &format!("<{}>", y.text()),
                        "drawing" | "AlternateContent" | "pict" | "object" => {
                            let mut inside = vec![];
                            y.walk(&mut |z| if z.is("txbxContent") {
                                inside.push(z);
                            });
                            let mut t = Canon { level: self.level, loose: self.loose, names: HashMap::new(), out: vec![], now: String::new(), look: String::new(), notes: HashMap::new() };
                            inside.iter().take(1).for_each(|z| t.blocks(z));
                            let extent = y.elems().next().map(|_| {
                                let mut s = String::new();
                                y.walk(&mut |z| if matches!(z.local(), "extent" | "simplePos" | "posOffset") && self.level >= Level::Letters { s += &properties(Some(z), &[]); s += &format!("{:?}", z.list()); });
                                s
                            }).unwrap_or_default();
                            self.now += &format!("<drawing {extent}{}>", t.out.join("/"));
                        }
                        _ => self.say(&look, &plain_xml(y)),
                    }
                }
            }
            "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" => {
                if self.level >= Level::Marks {
                    let n = self.name(x);
                    self.now += &format!("<{} {n}>", x.local());
                }
            }
            "proofErr" | "moveFromRangeStart" | "moveFromRangeEnd" | "moveToRangeStart" | "moveToRangeEnd" => {}
            "ins" | "del" | "moveFrom" | "moveTo" => {
                self.now += &format!("<{}>", x.local());
                x.elems().for_each(|y| self.inline(y, ""));
            }
            // The same as with its parts in runs.
            "fldSimple" => {
                if !self.loose {
                    self.now += &format!("<begin><{}><separate>", x.attr("instr").unwrap_or_default());
                }
                x.elems().for_each(|y| self.inline(y, ""));
                if !self.loose {
                    self.now += "<end>";
                }
            }
            n => {
                let tag = !self.loose && self.level >= Level::Letters && matches!(n, "hyperlink" | "sdt") || !self.loose && n == "fldSimple";
                let before = self.now.clone();
                if tag {
                    self.now += &format!("<{n} {}>", x.attr("anchor").or(x.attr("instr")).unwrap_or_default());
                }
                let len = self.now.len();
                let inside = if n == "sdt" { x.child("sdtContent") } else { Some(x) };
                inside.into_iter().flat_map(|e| e.elems()).filter(|y| !y.local().ends_with("Pr")).for_each(|y| self.inline(y, ""));
                if tag && self.now.len() == len {
                    self.now = before;
                } else if tag {
                    self.now += "</>";
                }
            }
        }
    }
    /// The numbers change from one time to another: they are called by the order they come in.
    fn name(&mut self, x: &Elem) -> String {
        let id = x.local()[..4].to_string() + &x.attr("id").unwrap_or_default();
        let n = self.names.len();
        self.names.entry(id).or_insert_with(|| x.attr("name").unwrap_or(format!("{n}"))).clone()
    }
}
/// The notes that nothing in the text marks are not seen.
pub(super) fn seen(e: &Editor, level: Level) -> Vec<String> {
    seen_as(e, level, false)
}
pub(super) fn seen_as(e: &Editor, level: Level, loose: bool) -> Vec<String> {
    let mut notes = HashMap::new();
    for o in &e.others {
        for n in o.tree.root.elems().filter(|n| matches!(n.local(), "footnote" | "endnote")) {
            notes.insert((n.is("endnote"), n.attr("id").unwrap_or_default()), n);
        }
    }
    let mut c = Canon { level, loose, names: HashMap::new(), out: vec![], now: String::new(), look: String::new(), notes };
    c.blocks(e.tree.root.child("body").unwrap());
    for o in e.others.iter().filter(|o| matches!(o.tree.root.local(), "hdr" | "ftr")) {
        c.out.push(o.tree.root.local().into());
        c.blocks(&o.tree.root);
    }
    c.out
}
pub(super) fn marks_in(v: &[String]) -> Vec<String> {
    let mut v: Vec<String> = v.iter().flat_map(|s| s.split('<')).filter(|s| ["bookmark", "comment", "sign"].iter().any(|k| s.starts_with(k))).filter_map(|s| s.split('>').next()).map(String::from).collect();
    v.sort();
    v
}
/// What there is before a place, without what is deleted.
pub(super) fn before(e: &Editor, s: TextPos) -> String {
    let mut o = String::new();
    // The text of a box is not before that of the paragraph it hangs from, nor after it.
    for p in e.ids.iter().filter(|p| e.same_story(**p, s.p)) {
        let t = e.logical(*p);
        let end = if *p == s.p { s.i } else { u32::MAX };
        for (a, x) in runs(&e.fonts(*p)) {
            if !x.deleted {
                o += t.get(a as usize..(a + x.len).min(end.max(a)) as usize).unwrap_or("<half a letter>");
            }
        }
        if *p == s.p {
            return o;
        }
    }
    format!("{o}<nowhere>")
}
pub(super) fn places(e: &Editor) -> Vec<TextPos> {
    e.ids.iter().flat_map(|p| {
        let t = e.logical(*p);
        (0..=t.len()).filter(|i| t.is_char_boundary(*i)).map(|i| TextPos { p: *p, i: i as u32 }).collect::<Vec<_>>()
    }).collect()
}

/// When an edit is tried, and what is kept of it when it is rejected.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum On {
    /// With and without something selected.
    Any,
    Caret,
    Selection,
}
pub(super) type Do = fn(&mut Editor, Selection) -> R<Selection>;
/// An edit; last, what is not recorded on purpose: it is there after rejecting.
pub(super) struct Edit {
    pub name: &'static str,
    pub on: On,
    pub make: Do,
    pub recorded: bool,
}
/// Taken to one of its places, that many sixths on.
fn dragged(e: &mut Editor, s: Selection, k: usize, copies: bool) -> R<Selection> {
    let v = places(e);
    let to = v[v.len() * k / 6];
    e.move_words(s, to, copies)
}
pub(super) fn keys(e: &mut Editor, mut s: Selection, t: &str) -> R<Selection> {
    for c in t.chars() {
        s = e.write(s, &c.to_string(), &[])?;
    }
    Ok(s)
}
const PIXEL: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";
fn find(e: &mut Editor, s: Selection, de: &str, a: &str, regex: bool, only: bool) -> R<Selection> {
    e.search = Search { regex, ..Default::default() };
    let r = if only {
        let t = e.logical(s.1.p);
        let at = find_with(&t, de, e.search).into_iter().find(|x| x.0 as u32 >= s.1.i).ok_or("none")?;
        e.replace(de, a, Some(TextPos { p: s.1.p, i: at.0 as u32 }), s)
    } else {
        e.replace(de, a, None, s)
    };
    e.search = Default::default();
    e.new_format = Default::default();
    r.and_then(|x| if x.0 == 0 { Err("none".into()) } else { Ok(x.1) })
}
pub(super) fn edits() -> Vec<Edit> {
    use On::*;
    let mut v: Vec<Edit> = vec![];
    let mut add = |name, on, make: Do| v.push(Edit { name, on, make, recorded: true });
    add("letters", Any, |e, s| keys(e, s, "ab c"));
    add("letters and backspace", Any, |e, s| {
        let s = keys(e, s, "ab")?;
        e.delete_forward(s.1, -1, false)
    });
    add("write in bold", Any, |e, s| e.write(s, "x", &[CharFormat::Bold(true)]));
    add("backspace", Caret, |e, s| e.delete_forward(s.1, -1, false));
    add("backspace three times", Caret, |e, s| {
        let s = e.delete_forward(s.1, -1, false)?;
        let s = e.delete_forward(s.1, -1, false)?;
        e.delete_forward(s.1, -1, false)
    });
    add("backspace and letter", Caret, |e, s| {
        let s = e.delete_forward(s.1, -1, false)?;
        e.write(s, "x", &[])
    });
    add("delete", Caret, |e, s| e.delete_forward(s.1, 1, false));
    add("delete three times", Caret, |e, s| {
        let s = e.delete_forward(s.1, 1, false)?;
        let s = e.delete_forward(s.1, 1, false)?;
        e.delete_forward(s.1, 1, false)
    });
    add("delete and letter", Caret, |e, s| {
        let s = e.delete_forward(s.1, 1, false)?;
        e.write(s, "x", &[])
    });
    add("backspace a word", Caret, |e, s| e.delete_forward(s.1, -1, true));
    add("delete a word", Caret, |e, s| e.delete_forward(s.1, 1, true));
    add("cut", Selection, |e, s| e.delete(s));
    add("delete the selection", Selection, |e, s| e.delete_onwards(s));
    add("enter", Any, |e, s| e.split(s));
    add("enter and letters", Any, |e, s| {
        let s = e.split(s)?;
        keys(e, s, "xy")
    });
    add("enter twice and backspace", Any, |e, s| {
        let s = e.split(s)?;
        let s = e.split(s)?;
        e.delete_forward(s.1, -1, false)
    });
    add("tab", Any, |e, s| e.write(s, "\t", &[]));
    add("line break", Any, |e, s| e.write(s, "\n", &[]));
    add("page break", Any, |e, s| e.page_break(s));
    add("column break", Any, |e, s| e.column_break(s));
    add("section break", Any, |e, s| e.section_break(s));
    add("paste a word", Any, |e, s| e.paste_text(s, "mn"));
    add("paste lines", Any, |e, s| e.paste_text(s, "m\n\nn"));
    add("paste a paragraph", Any, |e, s| {
        let c = Clip(vec![e.root(e.ids[0]).find(e.ids[0]).ok_or("")?.clone()], e.part_at(e.ids[0]), false, vec![]);
        e.paste(s, &c)
    });
    add("paste it all", Any, |e, s| {
        let all = places(e);
        let mut c = e.copy(e.spread((all[0], all[all.len() - 1]))).ok_or("nothing")?;
        // Without tracking, its page sections go too.
        c.3.clear();
        e.paste(s, &c)
    });
    add("paste html", Any, |e, s| e.paste_html(s, "<h1>T</h1><p>a <b>b</b></p><ul><li>c</li></ul>"));
    add("paste a table of html", Any, |e, s| e.paste_html(s, "<table><tr><td>t</td><td>u</td></tr></table>"));
    add("paste cells", Any, |e, s| {
        let mut o = open(&bytes_of(&format!("{}{}", table(2, &[format!("{}{}", cell("", &p(&r("t"))), cell("", &p(&r("u"))))]), p(""))));
        o.author = ME.into();
        let c = o.copy((TextPos { p: o.ids[0], i: 0 }, TextPos { p: o.ids[1], i: 1 })).ok_or("nothing")?;
        e.paste(s, &c)
    });
    add("duplicate", Selection, |e, s| {
        let c = e.copy(s).ok_or("nothing")?;
        e.paste((s.1, s.1), &c)
    });
    add("drag to the start", Selection, |e, s| e.move_text(s, e.start(), false));
    add("drag to the end", Selection, |e, s| e.move_text(s, e.final_(), false));
    add("drag a copy to the start", Selection, |e, s| e.move_text(s, e.start(), true));
    add("move paragraphs up", Any, |e, s| e.move_paragraphs(s, true));
    add("move paragraphs down", Any, |e, s| e.move_paragraphs(s, false));
    add("move paragraphs down and up", Any, |e, s| {
        let s = e.move_paragraphs(s, false)?;
        e.move_paragraphs(s, true)
    });
    add("sort", Selection, |e, s| e.sort_paragraphs(s, &SortBy { keys: vec![(None, true)], ..Default::default() }));
    add("replace all", Caret, |e, s| find(e, s, "ab", "xyz", false, false));
    add("replace all with nothing", Caret, |e, s| find(e, s, "ab", "", false, false));
    add("replace letters", Caret, |e, s| find(e, s, "[a-d]", "<$0>", true, false));
    add("replace one", Caret, |e, s| find(e, s, "[a-z]+", "x", true, true));
    add("replace with format", Caret, |e, s| {
        e.new_format = search::Format { italic: Some(true), ..Default::default() };
        find(e, s, "[a-c]+", "x", true, false)
    });
    add("replace the format", Caret, |e, s| {
        e.new_format = search::Format { italic: Some(true), ..Default::default() };
        find(e, s, "[a-c]+", "", true, false)
    });
    add("correct a word", Caret, |e, s| {
        let w = e.selection_or_word(s);
        if w.0 == w.1 { return Err("none".into()) }
        e.write(w, "corr", &[])
    });
    add("correct and go on", Caret, |e, s| {
        let w = e.selection_or_word(s);
        if w.0 == w.1 { return Err("none".into()) }
        let s = e.write(w, "corr", &[])?;
        keys(e, s, " y")
    });
    add("capitals", Any, |e, s| e.letter_case(s, Some(LetterCase::Upper)));
    add("bold", Any, |e, s| e.format_value(s, &[CharFormat::Bold(true)]));
    add("bold and not", Any, |e, s| {
        let s = e.format_value(s, &[CharFormat::Bold(true)])?;
        e.format_value(s, &[CharFormat::Bold(false)])
    });
    add("clear the format", Any, |e, s| e.format_value(s, &[CharFormat::Clear]));
    add("hide", Selection, |e, s| e.format_value(s, &[CharFormat::Hidden(true)]));
    add("language", Any, |e, s| e.format_value(s, &[CharFormat::Language("fr-FR".into())]));
    add("style of letters", Selection, |e, s| e.char_style(s, Some("Strong")));
    add("brush", Any, |e, s| {
        let b = e.pick_format((e.start(), e.end_of(e.ids[0]))).ok_or("nothing")?;
        e.brush(s, &b)
    });
    add("style", Any, |e, s| e.paragraphs_with(s, &ParaFormat::Style("H1".into())));
    add("centre", Any, |e, s| e.paragraphs_with(s, &ParaFormat::Align(Align::Center)));
    add("list", Any, |e, s| e.paragraphs_with(s, &ParaFormat::List(Some(false))));
    add("no list", Any, |e, s| e.paragraphs_with(s, &ParaFormat::List(None)));
    add("level", Any, |e, s| e.paragraphs_with(s, &ParaFormat::Level(1)));
    add("line spacing", Any, |e, s| e.paragraphs_with(s, &ParaFormat::LineSpacing(2.)));
    add("indent", Any, |e, s| e.paragraphs_with(s, &ParaFormat::Change(Box::new(ParaChange { left: Some(20.), tabs: Some(vec![]), ..Default::default() }))));
    add("more spacing", Any, |e, s| e.more_spacing(s, true));
    add("drop cap", Caret, |e, s| e.set_drop_cap(s, Some(DropCapSettings { lines: 3, letters: 1, distance: 0. })));
    add("no drop cap", Caret, |e, s| e.set_drop_cap(s, None));
    add("line", Any, |e, s| e.insert_line(s));
    add("dashes to line", Caret, |e, s| e.dashes_to_line(s));
    add("footnote", Any, |e, s| {
        let s = e.insert_note(s, false)?;
        e.write(s, "pie", &[])
    });
    add("endnote", Caret, |e, s| e.insert_note(s, true));
    add("link", Any, |e, s| e.set_link(s, "https://a.example/", "enlace"));
    add("no link", Any, |e, s| e.remove_link(s));
    add("page number", Any, |e, s| e.insert_field(s, NewField::Page, 1, 1));
    add("date", Any, |e, s| e.insert_date(s, "d/M/yy", "es-ES", true));
    add("picture", Any, |e, s| e.insert_image(s, PIXEL.to_vec(), "png", 4, 4));
    add("shape", Caret, |e, s| e.insert_shape(s, &NewShape { kind: ShapeKind::Rectangle, fill: None, shape_outline: Some((1., 0)), text: "f".into(), width: 40., height: 20., x: None, y: 0. }));
    add("caption", Caret, |e, s| e.insert_caption(s, "Figura", "pie"));
    add("table", Any, |e, s| e.insert_table(s, 2, 2));
    add("row after", Caret, |e, s| e.table(s.1, false, false));
    add("row before", Caret, |e, s| e.table_before(s.1, false));
    add("no row", Caret, |e, s| e.table(s.1, false, true));
    add("column after", Caret, |e, s| e.table(s.1, true, false));
    add("no column", Caret, |e, s| e.table(s.1, true, true));
    add("no table", Caret, |e, s| e.remove_table(s.1));
    add("next cell", Caret, |e, s| e.adjacent_cell(s.1, 1));
    add("merge cells", Selection, |e, s| e.merge_cells(s));
    add("split a cell", Caret, |e, s| e.split_cell(s.1));
    add("split the table", Caret, |e, s| e.split_table(s));
    add("join the tables", Caret, |e, s| e.join_tables(s));
    add("table to text", Caret, |e, s| e.table_to_text(s.1, "\t"));
    add("table to paragraphs", Caret, |e, s| e.table_to_text(s.1, "\n"));
    add("text to table", Selection, |e, s| e.text_to_table(s, "\t", false));
    add("sort the table", Caret, |e, s| e.sort_table(s.1, &SortBy { keys: vec![(Some(0), true)], ..Default::default() }));
    add("shade the cell", Any, |e, s| e.cell_props(s, &CellProps { shading: Some(Some(0xFF)), ..Default::default() }));
    add("borders of the cell", Any, |e, s| e.cell_borders(s, Sides { top: true, bottom: true, left: true, right: true, rows: true, columns: true }, Some(CellLine { kind: LineKind::Double, width: 1., color: 0xFF })));
    add("margins of the cell", Any, |e, s| e.set_cell_margins(s, [1., 2., 3., 4.], false));
    add("margins of the table", Any, |e, s| e.set_cell_margins(s, [1., 2., 3., 4.], true));
    add("turn the cell", Any, |e, s| e.turn_cell_text(s, 1));
    add("height of the row", Any, |e, s| e.set_rows_height(s, false, Some((40., true))));
    add("width of the column", Caret, |e, s| e.set_columns_width(s, &[], 33.));
    add("look of the table", Any, |e, s| e.set_table_look(s, &TableLook { style: String::new(), parts: [true; 6] }, true));
    add("table in the middle", Any, |e, s| {
        let p = e.table_props(s.1.p).ok_or("none")?;
        e.set_table_props(s, &TableProps { align: Align::Center, width: Some(77.), header: 1, rows_split: !p.rows_split, ..p })
    });
    add("equation", Caret, |e, s| e.insert_equation(s, &Default::default()));
    add("form text", Caret, |e, s| e.insert_form(s, "f", &super::forms::FormKind::Text));
    add("form box", Caret, |e, s| e.insert_form(s, "f", &super::forms::FormKind::Check(true)));
    add("contents", Any, |e, s| e.insert_toc(s, &|_| Some(1)));
    add("bibliography", Any, |e, s| e.insert_bibliography(s, "Sources"));
    add("figures", Any, |e, s| e.insert_table_of_figures(s, "Figura", "Figures", &|_| Some(1)));
    add("index", Any, |e, s| e.insert_alphabetical_index(s, "Index", true, &|_| Some(1)));
    add("index entry", Any, |e, s| e.insert_index_entry(s, "word", ""));
    // What Word does not record either.
    let mut add = |name, on, make: Do| v.push(Edit { name, on, make, recorded: false });
    add("comment", Any, |e, s| e.set_comment(s, "nota"));
    add("bookmark", Any, |e, s| e.set_bookmark(s, "marca"));
    v
}
/// Replacing from one paragraph to another, and dragging. Apart: in a sweep they go after the others, so that a few of all
/// of those are always the same few.
fn line_edits() -> Vec<Edit> {
    use On::*;
    let mut v: Vec<Edit> = vec![];
    let mut add = |name, on, make: Do| v.push(Edit { name, on, make, recorded: true });
    add("join the lines", Caret, |e, s| find(e, s, "\\n", " ", true, false));
    add("join what ends in a letter", Caret, |e, s| find(e, s, "([a-z])\\n([a-z])", "$1$2", true, false));
    add("remove the empty lines", Caret, |e, s| find(e, s, "^\\s*$", "", true, false));
    add("two ends are one", Caret, |e, s| find(e, s, "\\n\\n+", "\\n", true, false));
    add("one line of each letter", Caret, |e, s| find(e, s, "([a-c])", "$1\\n", true, false));
    add("lines the other way round", Caret, |e, s| find(e, s, "(\\w*)\\n(\\w*)", "$2\\n$1", true, false));
    // As with the mouse, somewhere in between: in a field, a link, a cell or a text box.
    add("drag to the first part", Selection, |e, s| dragged(e, s, 1, false));
    add("drag to the second part", Selection, |e, s| dragged(e, s, 2, false));
    add("drag to the third part", Selection, |e, s| dragged(e, s, 3, false));
    add("drag to the fourth part", Selection, |e, s| dragged(e, s, 4, false));
    add("drag to the last part", Selection, |e, s| dragged(e, s, 5, false));
    add("drag a copy to the middle", Selection, |e, s| dragged(e, s, 3, true));
    add("spaces are lines", Caret, |e, s| find(e, s, " ", "^p^px", false, false));
    v
}

/// What came out wrong with an edit in a place.
#[derive(Clone, Debug)]
pub(super) struct Wrong {
    pub what: String,
    pub edit: &'static str,
    pub body: &'static str,
    pub said: String,
}
pub(super) fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|e| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())
}
/// An edit in a place, with and without tracking.
fn tried(name: &'static str, bytes: &[u8], edit: &Edit, (a, b): ((usize, u32), (usize, u32))) -> Vec<Wrong> {
    let mut wrong: Vec<Wrong> = vec![];
    let place = format!("{}:{}-{}:{}", a.0, a.1, b.0, b.1);
    let mut say = |what: &str, said: String| wrong.push(Wrong { what: what.into(), edit: edit.name, body: name, said: format!("{place} {said}") });
    let one = |tracks: bool| {
        let mut e = open(bytes);
        e.doc.track_changes = tracks;
        let at = |e: &Editor, q: (usize, u32)| TextPos { p: e.ids[q.0], i: q.1 };
        let s = (at(&e, a), at(&e, b));
        let s = if a == b { s } else { e.spread(s) };
        (edit.make)(&mut e, s).map(|s| (e, s))
    };
    let (plain, tracked) = match (guarded(|| one(false)), guarded(|| one(true))) {
        (Ok(p), Ok(t)) => (p, t),
        (p, t) => {
            say("panic", format!("{:?} {:?}", p.err(), t.err()));
            return wrong;
        }
    };
    let ((mut plain, ps), (mut e, s)) = match (plain, tracked) {
        (Ok(p), Ok(t)) => (p, t),
        (Err(_), Err(_)) => return wrong,
        (Err(p), Ok(_)) if p == "none" => return wrong,
        (Ok(_), Err(t)) if t.starts_with("desactiva el control de cambios") => return wrong,
        (p, t) => {
            let r = |x: R<_>| x.err();
            say("only one can be done", format!("{:?} {:?}", r(p.map(|_| ())), r(t.map(|_| ()))));
            return wrong;
        }
    };
    if !plain.exists(ps.0) || !plain.exists(ps.1) {
        say("cursor nowhere without tracking", String::new());
    } else if !e.exists(s.0) || !e.exists(s.1) {
        say("cursor nowhere", String::new());
    } else {
        let (is, should) = ((before(&e, s.0), before(&e, s.1)), (before(&plain, ps.0), before(&plain, ps.1)));
        // Sorting the rows takes the cursor along, but not one that somebody else had deleted.
        if is != should && !(name == "rows of others" && edit.name == "sort the table") {
            say("cursor", format!("{is:?} {should:?}"));
        }
    }
    // An index goes before the paragraph that is seen at the cursor, and that is all the text up to an
    // end that is not struck out: not between two that somebody else has joined, as without tracking.
    let before_both = a == b && name == "marks of others" && a.0 == 2 && ["contents", "bibliography", "figures", "index"].contains(&edit.name);
    if before_both {
        wrong.retain(|w| w.what != "cursor");
    }
    let mut say = |what: &str, said: String| wrong.push(Wrong { what: what.into(), edit: edit.name, body: name, said: format!("{place} {said}") });
    let marked = seen(&e, Level::Marks);
    let recorded = marked != seen(&plain, Level::Marks);
    let mut was = open(bytes);
    let result = guarded(|| {
        let everything = |e: &mut Editor, accept: bool| {
            let s = (e.start(), e.start());
            e.resolve_all_changes(s, accept).unwrap_or(s);
        };
        everything(&mut plain, true);
        everything(&mut was, false);
        let mut o = vec![];
        for accept in [true, false] {
            let should_be = if accept { &plain } else { &was };
            if accept || edit.recorded {
                let steps = e.undo_step_count();
                everything(&mut e, accept);
                // What is typed where something has just been struck out has its format, which is
                // still there; without tracking there is only that of what is beside it.
                let levels = if accept && edit.name.contains("and letter") { &[Level::Text][..] } else { &[Level::Text, Level::Letters, Level::Paragraphs, Level::Marks] };
                for level in levels.iter().copied() {
                    let (mut is, mut should) = (seen(&e, level), seen(should_be, level));
                    if accept && level == Level::Marks {
                        // What is written goes after what is struck out: a mark between both is at
                        // its other side. What matters is that they are the same.
                        (is, should) = (marks_in(&is), marks_in(&should));
                    }
                    if is != should && accept && level <= Level::Letters && matches!(name, "field" | "link" | "control") && seen_as(&e, Level::Text, true) == seen_as(should_be, Level::Text, true) {
                        // The same text, at one side or the other of the end of a field, a link or
                        // a control: what is struck out keeps it open, and without it it is not
                        // there to be written next to.
                        o.push(("accept, at the edge".into(), format!("\n   is     {is:?}\n   should {should:?}\n   marked {marked:?}")));
                        break;
                    }
                    if is != should && accept && level == Level::Text && (matches!(name, "marks of others" | "rows of others") && ["move par", "sort", "table to", "text to"].iter().any(|n| edit.name.starts_with(n))
                        || before_both
                        // Of one left with only what others deleted, an index takes the place.
                        || matches!(name, "text of others" | "move") && matches!(edit.name, "contents" | "bibliography" | "figures" | "index")) {
                        // What is moved is a copy, without what somebody else had deleted in it: the
                        // break after it or a row. Without tracking they go on deleted elsewhere.
                        o.push(("accept, what others deleted".into(), format!("\n   is     {is:?}\n   should {should:?}\n   marked {marked:?}")));
                        break;
                    }
                    if is != should && accept && level == Level::Paragraphs && (a.0 != b.0 || edit.name.starts_with("move par") || edit.name == "backspace three times" || name == "marks of others") {
                        // Two paragraphs with a deleted mark between them are one with the format of the
                        // first, or of the second if nothing of the first stays. The marks do not say
                        // when each thing was deleted, nor by whom first: without tracking that counts.
                        o.push(("accept, format of what follows".into(), format!("\n   is     {is:?}\n   should {should:?}\n   marked {marked:?}")));
                        break;
                    }
                    if is != should && name == "merged cells" && ["column after", "no column"].contains(&edit.name) {
                        // With a cell across the column it is not recorded, or only its text.
                        o.push(("column across a cell".into(), format!("\n   is     {is:?}\n   should {should:?}\n   marked {marked:?}")));
                        break;
                    }
                    if is != should {
                        o.push((format!("{} {level:?}", if accept { "accept" } else if recorded { "reject" } else { "not recorded" }), format!("\n   is     {is:?}\n   should {should:?}\n   marked {marked:?}")));
                        break;
                    }
                }
                if e.doc.has_changes {
                    o.push(("changes left".into(), String::new()));
                }
                if e.undo_step_count() != steps {
                    e.undo(false);
                }
                if seen(&e, Level::Marks) != marked {
                    o.push(("undo of resolving".into(), String::new()));
                }
            }
        }
        while e.undo(false).is_some() {}
        o
    });
    match result {
        Ok(v) => v.into_iter().for_each(|(w, s)| say(&w, s)),
        Err(x) => say("panic", x),
    }
    let start = open(bytes);
    if seen(&e, Level::Marks) != seen(&start, Level::Marks) {
        say("undo", String::new());
    }
    wrong
}
/// Every edit in every place of the documents that `chosen` says.
fn sweep(chosen: &(dyn Fn(usize) -> bool + Sync), body: Option<&str>, name: Option<&str>) -> Vec<Wrong> {
    let mut work = vec![];
    let with_lines = || edits().into_iter().chain(line_edits()).collect::<Vec<_>>();
    let (all, first) = (with_lines(), edits().len());
    let bodies: Vec<_> = bodies().into_iter().filter(|b| body.is_none_or(|x| b.0 == x)).map(|(n, b)| (n, bytes_of(&b))).collect();
    for (k, (_, bytes)) in bodies.iter().enumerate() {
        let e = open(bytes);
        let v: Vec<(usize, u32)> = places(&e).into_iter().map(|q| (e.order[&q.p], q.i)).collect();
        for (i, a) in v.iter().enumerate() {
            // The number of a note stays when it is deleted: what is written is as good on either side.
            let numbered = |b: &(usize, u32)| a != b && e.fonts(e.ids[a.0]).first().is_some_and(|x| x.id == 0) && a.1 == 0;
            for b in v[i..].iter().filter(|b| e.same_story(e.ids[a.0], e.ids[b.0]) && !numbered(b)) {
                for (n, x) in all.iter().enumerate().filter(|x| name.is_none_or(|n| x.1.name == n)) {
                    if x.on == On::Any || (x.on == On::Caret) == (a == b) {
                        work.push((k, n, *a, *b));
                    }
                }
            }
        }
    }
    work.sort_by_key(|w| w.1 >= first);
    let work: Vec<_> = work.into_iter().enumerate().filter(|(i, _)| chosen(*i)).map(|x| x.1).collect();
    eprintln!("{} edits", work.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::env::var("THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or(3);
    std::thread::scope(|s| {
        let hands: Vec<_> = (0..threads).map(|_| s.spawn(|| {
            let (all, mut o) = (with_lines(), vec![]);
            while let Some((k, n, a, b)) = work.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                o.extend(tried(bodies[*k].0, &bodies[*k].1, &all[*n], (*a, *b)));
            }
            o
        })).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}
fn told(v: &[Wrong], examples: usize) -> String {
    let mut by: std::collections::BTreeMap<(String, &str), Vec<&Wrong>> = Default::default();
    v.iter().for_each(|w| by.entry((w.what.clone(), w.edit)).or_default().push(w));
    let mut totals: std::collections::BTreeMap<&str, usize> = Default::default();
    v.iter().for_each(|w| *totals.entry(&w.what).or_default() += 1);
    let mut o = format!("{} wrong\n{totals:#?}\n", v.len());
    for ((what, edit), v) in by {
        let mut bodies: std::collections::BTreeMap<&str, usize> = Default::default();
        v.iter().for_each(|w| *bodies.entry(w.body).or_default() += 1);
        o += &format!("{what} | {edit}: {} {bodies:?}\n", v.len());
        let mut v = v.clone();
        v.sort_by_key(|w| w.said.len());
        v.iter().take(examples).for_each(|w| o += &format!("  @{} {}\n", w.body, w.said));
    }
    o
}
/// All of it, or what BODY and EDIT say: `cargo test -p document sweep_all -- --ignored --nocapture`.
#[test]
#[ignore]
fn sweep_all() {
    std::panic::set_hook(Box::new(|_| {}));
    let env = |n: &str| std::env::var(n).ok();
    let every: usize = env("EVERY").and_then(|n| n.parse().ok()).unwrap_or(1);
    let v = sweep(&|i| i % every == 0, env("BODY").as_deref(), env("EDIT").as_deref());
    println!("{}", told(&v, env("EXAMPLES").and_then(|n| n.parse().ok()).unwrap_or(1)));
}
/// Saves in OUT some of the documents before editing and after, with and without tracking, for other
/// programs to accept and reject them.
#[test]
#[ignore]
fn save_edited() {
    let env = |n: &str| std::env::var(n).ok();
    let out = env("OUT").expect("OUT: where to");
    let every: usize = env("EVERY").and_then(|n| n.parse().ok()).unwrap_or(97);
    let mut k = 0;
    for (name, body) in bodies() {
        let bytes = bytes_of(&body);
        std::fs::write(format!("{out}/{name}.docx"), open(&bytes).bytes().unwrap()).unwrap();
        let v = places(&open(&bytes)).len();
        for x in edits().iter().filter(|x| env("EDIT").is_none_or(|n| n.split(',').any(|n| x.name == n))) {
            for (a, b) in (0..v).flat_map(|a| (a..v).map(move |b| (a, b))).filter(|q| x.on == On::Any || (x.on == On::Caret) == (q.0 == q.1)) {
                k += 1;
                if k % every != 0 {
                    continue;
                }
                let saved = |tracks: bool| {
                    let mut e = open(&bytes);
                    e.doc.track_changes = tracks;
                    let p = places(&e);
                    let s = if a == b { (p[a], p[a]) } else { e.spread((p[a], p[b])) };
                    if !e.same_story(s.0.p, s.1.p) { return Err("".into()) }
                    (x.make)(&mut e, s)?;
                    e.bytes()
                };
                if let (Ok(plain), Ok(tracked)) = (saved(false), saved(true)) {
                    for (how, bytes) in [("plain", plain), ("tracked", tracked)] {
                        std::fs::write(format!("{out}/{name}@{}@{a}-{b}@{how}.docx", x.name), bytes).unwrap();
                    }
                }
            }
        }
    }
}
/// What must never happen. The rest has its reason: see [`tried`].
fn grave(w: &Wrong) -> bool {
    const LEFT: [&str; 6] = ["column across a cell", "not recorded", "accept, what others deleted", "accept, at the edge", "accept, format of what follows", "cursor nowhere without tracking"];
    // What is moved whole keeps its bookmarks and its comments.
    const MOVED: [&str; 5] = ["text to table", "table to text", "sort", "move paragraphs", "drag to the"];
    let whole = w.edit == "text to table" || w.body == "comment and bookmark in a word" && MOVED.iter().any(|x| w.edit.starts_with(x));
    (whole || !w.what.ends_with(" Marks")) && !LEFT.iter().any(|x| w.what.starts_with(x))
}
/// A few of all of them, always the same.
#[test]
fn accepting_is_editing_and_rejecting_is_not_having_edited() {
    let v: Vec<Wrong> = sweep(&|i| i % 23 == 0, None, None).into_iter().filter(grave).collect();
    assert!(v.is_empty(), "{}", told(&v, 3));
}
/// Those that once went wrong, one of each kind: in which document, from where to where and doing
/// what.
#[test]
fn what_went_wrong_once() {
    #[rustfmt::skip]
    const CASES: &[(&str, &str, &[&str])] = &[
        ("comment and bookmark over two", "0:0-1:1", &["date"]),
        ("comment and bookmark over two", "0:1-0:1", &["replace all with nothing"]),
        ("control", "0:1-0:1", &["replace letters"]),
        ("control", "0:1-0:2", &["enter", "enter twice and backspace", "section break"]),
        ("control", "0:2-0:2", &["enter and letters", "paste a table of html", "paste html", "paste lines"]),
        ("control", "0:2-0:4", &["drag a copy to the start", "duplicate"]),
        ("empty ones", "0:0-2:0", &["column break"]),
        ("field", "0:0-0:0", &["replace all"]),
        ("field", "0:1-0:1", &["replace all"]),
        ("formats of others", "0:0-0:0", &["delete and letter"]),
        ("formats of others", "0:0-0:1", &["date"]),
        ("formats of others", "0:0-0:2", &["page number"]),
        ("formats of others", "0:1-0:1", &["backspace and letter"]),
        ("formats of others", "0:3-1:0", &["letters", "letters and backspace", "line break", "page break", "paste a word", "paste lines", "tab"]),
        ("formats of others", "0:3-1:1", &["enter and letters"]),
        ("link", "0:0-0:2", &["footnote"]),
        ("link", "0:1-0:2", &["duplicate"]),
        ("link", "0:1-0:3", &["picture"]),
        ("link", "0:2-0:2", &["replace all", "column break", "page break", "paste a paragraph", "paste it all"]),
        ("link", "0:3-0:3", &["replace with format", "shape"]),
        ("marks of others", "0:0-1:0", &["column break"]),
        ("marks of others", "0:1-0:1", &["delete", "delete a word", "delete and letter", "delete three times"]),
        ("marks of others", "0:1-1:0", &["cut", "delete the selection", "drag to the end", "drag to the start", "enter", "enter and letters", "enter twice and backspace", "letters", "letters and backspace", "line break", "page break", "paste a paragraph", "paste a word", "paste lines", "picture", "section break", "tab", "write in bold"]),
        ("marks of others", "0:1-1:1", &["duplicate", "paste html", "paste it all"]),
        ("marks of others", "0:1-2:0", &["paste a table of html"]),
        ("marks of others", "1:0-1:0", &["backspace", "backspace a word", "backspace and letter"]),
        ("marks of others", "1:0-4:1", &["cut", "delete the selection"]),
        ("marks of others", "1:1-2:0", &["drag to the end", "drag to the start"]),
        ("marks of others", "1:1-3:0", &["date", "footnote", "page number", "paste a paragraph"]),
        ("marks of others", "1:1-4:0", &["enter", "enter and letters", "enter twice and backspace", "paste it all", "paste lines", "section break"]),
        ("marks of others", "2:0-2:0", &["backspace", "backspace a word", "backspace three times"]),
        ("marks of others", "3:0-3:0", &["backspace three times"]),
        ("merged cells", "0:1-1:0", &["drag a copy to the start"]),
        ("merged cells", "0:1-5:0", &["drag to the start"]),
        ("merged cells", "1:0-1:0", &["paste cells"]),
        ("merged cells", "1:1-3:1", &["hide"]),
        ("merged cells", "2:1-7:0", &["drag to the end"]),
        ("move", "0:1-0:3", &["paste a word"]),
        ("move", "0:2-0:3", &["page number"]),
        ("note", "2:0-2:0", &["picture", "shape"]),
        ("note", "2:0-2:1", &["paste a table of html", "paste cells", "paste html", "enter", "enter twice and backspace", "list"]),
        ("note", "2:0-2:2", &["paste a paragraph", "paste a table of html"]),
        ("note", "2:1-2:1", &["paste cells"]),
        ("note", "2:2-2:2", &["correct and go on"]),
        ("own changes", "0:0-0:0", &["replace letters", "dashes to line"]),
        ("own changes", "0:1-0:3", &["footnote"]),
        ("own changes", "0:1-0:5", &["page number"]),
        ("own changes", "0:1-0:6", &["date"]),
        ("own changes", "0:3-0:6", &["letters", "letters and backspace", "paste a word", "write in bold"]),
        ("own changes", "0:5-0:5", &["delete three times"]),
        ("own changes", "0:6-0:6", &["replace all with nothing", "replace with format"]),
        ("own changes", "1:0-1:0", &["dashes to line"]),
        ("rows of others", "5:0-5:0", &["correct a word"]),
        ("rows of others", "6:1-6:1", &["correct and go on"]),
        ("signs", "1:1-1:2", &["drag to the start"]),
        ("simple field", "0:0-0:0", &["capitals", "correct a word", "delete and letter", "replace one", "correct and go on"]),
        ("simple field", "0:0-0:1", &["column break", "capitals", "enter and letters", "page break"]),
        ("simple field", "0:0-0:2", &["column break", "letters", "letters and backspace", "line break", "tab", "write in bold"]),
        ("simple field", "0:1-0:1", &["replace with format", "shape"]),
        ("simple field", "0:1-0:2", &["line break", "tab"]),
        ("simple field", "0:2-0:2", &["page break", "paste a word", "picture"]),
        ("simple field", "0:3-0:3", &["backspace and letter"]),
        ("tables together", "0:1-2:1", &["drag to the end"]),
        ("tables together", "1:0-2:0", &["drag to the end"]),
        ("text box", "0:0-0:2", &["date", "drag to the end", "footnote", "letters", "letters and backspace", "line break", "page number", "paste a word", "paste it all", "paste lines", "write in bold"]),
        ("text box", "0:0-0:3", &["column break", "cut", "enter", "enter and letters", "hide", "page break", "paste a paragraph", "paste a table of html", "paste cells", "picture", "section break"]),
        ("text box", "0:0-2:0", &["paste it all"]),
        ("text box", "0:1-0:1", &["delete", "delete a word", "delete and letter", "delete three times"]),
        ("text box", "0:1-0:2", &["delete the selection", "drag to the start", "drag to the third part"]),
        ("text box", "0:1-0:3", &["enter twice and backspace", "tab"]),
        ("text box", "0:1-2:0", &["drag to the end", "paste a paragraph"]),
        ("text box", "0:2-0:2", &["backspace", "backspace a word", "backspace and letter", "dashes to line"]),
        ("text box", "0:2-2:0", &["footnote", "paste html", "paste lines", "picture"]),
        ("text box", "0:2-2:1", &["delete the selection", "paste it all"]),
        ("text box", "0:3-0:3", &["backspace three times"]),
        ("merged cells", "1:0-1:0", &["no row", "no table", "row after", "row before", "table to text", "table to paragraphs"]),
        ("merged cells", "2:0-2:0", &["no row", "row before", "table"]),
        ("table in a table", "2:0-2:0", &["no row", "no table", "row after", "sort the table", "table to text"]),
        ("table in a table", "5:0-5:0", &["next cell", "no table", "sort the table"]),
        ("rows of others", "2:0-2:0", &["no row", "row before", "row after", "no table"]),
        ("tables together", "0:0-0:0", &["no row", "no table", "table to paragraphs"]),
        ("headings", "0:1-1:1", &["move paragraphs up", "sort", "text to table"]),
        ("lists", "0:0-1:1", &["move paragraphs down", "sort", "text to table"]),
        ("comment and bookmark over two", "1:0-2:0", &["move paragraphs down and up", "sort"]),
        ("comment and bookmark in a word", "0:1-0:3", &["link", "text to table", "style of letters", "more spacing"]),
        ("link", "0:2-0:2", &["link", "no link"]),
        ("own changes", "0:2-0:6", &["link", "style of letters", "more spacing", "move paragraphs down"]),
        ("sections", "1:1-1:1", &["caption", "table"]),
        ("text of others", "0:4-0:4", &["link", "form text", "form box"]),
        ("note", "0:0-0:1", &["link", "caption", "move paragraphs down", "text to table"]),
        ("word in pieces", "0:0-0:0", &["replace one"]),
        ("words", "0:5-2:1", &["write in bold"]),
        ("marks of others", "2:0-2:0", &["bibliography", "index", "contents", "figures"]),
        ("marks of others", "2:0-2:1", &["bibliography", "index", "contents", "figures"]),
        ("marks of others", "2:0-4:0", &["bibliography", "index", "contents", "figures"]),
        ("marks of others", "1:0-2:1", &["text to table"]),
        ("field", "0:2-0:4", &["bibliography", "index", "contents", "figures"]),
        ("comment and bookmark over two", "0:1-0:3", &["bibliography", "index", "contents", "figures"]),
        ("comment and bookmark over two", "0:3-1:2", &["bibliography", "index", "contents", "figures"]),
        ("comment and bookmark over two", "0:0-1:1", &["text to table", "move paragraphs down"]),
        ("comment and bookmark in a word", "0:3-0:4", &["text to table", "move paragraphs down", "move paragraphs down and up", "sort", "drag to the end", "drag to the start"]),
        ("marks of others", "2:0-2:0", &["index"]),
        ("comment and bookmark in a word", "0:4-0:5", &["bibliography", "index", "contents", "figures"]),
    ];
    let (docs, edits) = (bodies(), edits().into_iter().chain(line_edits()).collect::<Vec<_>>());
    let mut wrong = vec![];
    for (body, places, names) in CASES {
        let (name, body) = docs.iter().find(|b| b.0 == *body).unwrap();
        let bytes = bytes_of(body);
        let mut n = places.split([':', '-']).map(|x| x.parse::<u32>().unwrap());
        let mut place = || (n.next().unwrap() as usize, n.next().unwrap());
        let (a, b) = (place(), place());
        for x in *names {
            wrong.extend(tried(name, &bytes, edits.iter().find(|e| e.name == *x).unwrap(), (a, b)));
        }
    }
    wrong.retain(grave);
    assert!(wrong.is_empty(), "{}", told(&wrong, 3));
}

/// Edits one of the documents, and gives the text with its marks, accepted and rejected.
pub(super) fn after(name: &str, tracks: bool, make: impl Fn(&mut Editor) -> R<Selection>) -> [Vec<String>; 3] {
    let body = bodies().into_iter().find(|b| b.0 == name).unwrap().1;
    let done = || {
        let mut e = open(&bytes_of(&body));
        e.doc.track_changes = tracks;
        make(&mut e).unwrap();
        e
    };
    [None, Some(true), Some(false)].map(|accept| {
        let mut e = done();
        if let Some(accept) = accept {
            let s = (e.start(), e.start());
            e.resolve_all_changes(s, accept).unwrap();
        }
        seen(&e, Level::Text)
    })
}
fn untouched(name: &str) -> Vec<String> {
    after(name, true, |e| Ok((e.start(), e.start())))[2].clone()
}
pub(super) fn at(e: &Editor, k: usize, i: u32) -> TextPos {
    TextPos { p: e.ids[k], i }
}
#[test]
fn text_typed_beside_a_simple_field_is_not_lost() {
    let all = p(&format!("<w:fldSimple w:instr=\" AUTHOR \">{}</w:fldSimple>{}", r("Ana"), r(" b")));
    for i in [0, 1] {
        let mut e = open(&bytes_of(&all));
        e.doc.track_changes = true;
        let s = at(&e, 0, i);
        keys(&mut e, (s, s), "xy").unwrap();
        e.resolve_all_changes((s, s), true).unwrap();
        let t = seen(&e, Level::Text).concat();
        assert!(if i == 0 { t.starts_with("P xy<") } else { t.contains(">xy b") }, "{i}: {t}");
    }
}
#[test]
fn deleting_past_a_text_box_does_not_copy_its_text() {
    for typed in ["", "z"] {
        let [marked, accepted, rejected] = after("text box", true, |e| {
            let s = (e.start(), e.final_());
            if typed.is_empty() { e.delete(s) } else { e.write(s, typed, &[]) }
        });
        assert_eq!(marked.concat().matches("xy").count(), 1, "{marked:?}");
        assert_eq!(accepted.concat(), format!("P {typed}"));
        assert_eq!(rejected, untouched("text box"));
    }
}
/// All together and from the list; one that was on nothing before stays.
#[test]
fn a_comment_and_a_bookmark_go_with_their_text() {
    let point = "<w:bookmarkStart w:id=\"7\" w:name=\"punto\"/><w:bookmarkEnd w:id=\"7\"/>";
    let body = bodies().into_iter().find(|b| b.0 == "comment and bookmark in a word").unwrap().1.replacen("<w:p>", &format!("<w:p>{point}"), 1);
    let marks = |e: &Editor| marks_in(&seen(e, Level::Marks)).len();
    for one_by_one in [false, true] {
        for (accept, left) in [(true, 2), (false, 7)] {
            let mut e = open(&bytes_of(&body));
            e.doc.track_changes = true;
            let s = e.delete((at(&e, 0, 0), at(&e, 0, 4))).unwrap();
            assert_eq!(marks(&e), 7);
            if one_by_one {
                let v = e.list_changes();
                e.resolve_changes(s, &v, accept).unwrap();
            } else {
                e.resolve_all_changes(s, accept).unwrap();
            }
            assert_eq!(marks(&e), left, "{one_by_one} {accept}");
        }
    }
}
/// The text of the paragraphs, each with what happens to its mark.
fn marked_paragraphs(e: &Editor) -> Vec<String> {
    e.ids.iter().map(|p| {
        let x = e.root(*p).find(*p).unwrap();
        format!("{}{}", e.logical(*p), resolve::mark_change(x).map_or(String::new(), |m| format!(" {}", m.local())))
    }).collect()
}
#[test]
fn a_deleted_table_stays_struck_out() {
    let edit = |name: &str| edits().into_iter().find(|x| x.name == name).unwrap().make;
    for (name, rows) in [("no table", 2), ("no row", 1), ("table to text", 2)] {
        let make = edit(name);
        let go = |e: &mut Editor| { let s = at(e, 1, 0); make(e, (s, s)) };
        let [_, accepted, rejected] = after("merged cells", true, go);
        assert_eq!(accepted, after("merged cells", false, go)[0], "{name}");
        assert_eq!(rejected, untouched("merged cells"), "{name}");
        // As Word writes it: the row, its text and the marks of its paragraphs.
        let mut e = open(&bytes_of(&bodies().into_iter().find(|b| b.0 == "merged cells").unwrap().1));
        e.doc.track_changes = true;
        go(&mut e).unwrap();
        let mut n = (0, 0);
        e.tree.root.walk(&mut |x| {
            n.0 += (x.is("tr") && x.child("trPr").is_some_and(|q| q.child("del").is_some())) as usize;
            n.1 += (x.is("delText") && ["b", "c"].contains(&x.text().as_str())) as usize;
        });
        assert_eq!(n, (rows, 2), "{name}");
    }
}
#[test]
fn a_row_accepted_alone_hands_its_merge_over() {
    for (accept, rows) in [(true, 1), (false, 2)] {
        let mut e = open(&bytes_of(&bodies().into_iter().find(|b| b.0 == "merged cells").unwrap().1));
        e.doc.track_changes = true;
        let s = at(&e, 1, 0);
        e.table(s, false, true).unwrap();
        let s = at(&e, 1, 0);
        e.decide((s, s), accept).unwrap();
        assert!(!e.doc.has_changes);
        let mut starts = vec![];
        e.tree.root.walk(&mut |x| if x.is("tr") { starts.push(resolve::begins_merge(x)) });
        assert_eq!((starts.len(), starts[0]), (rows, true));
    }
}
#[test]
fn moved_paragraphs_leave_theirs_struck_out() {
    let mut e = open(&bytes_of(&[p(&r("a")), p(&r("b")), p(&r("c"))].concat()));
    e.doc.track_changes = true;
    let s = at(&e, 0, 1);
    let s = e.move_paragraphs((s, s), false).unwrap();
    assert_eq!(marked_paragraphs(&e), ["a del", "b", "a ins", "c"]);
    // It goes on from there, and it is not struck out twice.
    let s = e.move_paragraphs(s, false).unwrap();
    assert_eq!(marked_paragraphs(&e), ["a del", "b", "c ins", "a"]);
    assert_eq!((e.logical(s.0.p), s.0.i), ("a".to_string(), 1));
    e.undo(false);
    e.undo(false);
    assert_eq!(marked_paragraphs(&e), ["a", "b", "c"]);
}
#[test]
fn a_chapter_that_is_moved_can_be_rejected() {
    let h = |t: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr>{}</w:p>", r(t));
    let table = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:tcPr/>{}</w:tc></w:tr></w:tbl>", p(&r("cell")));
    let xml = [p(&r("front")), h("One"), p(&r("a")), h("Two"), table, p(&r("b")), h("Three"), p(&r("c"))].concat();
    let texts = |e: &Editor| e.ids.iter().map(|p| e.logical(*p)).collect::<Vec<_>>();
    let title = |e: &Editor, t: &str| *e.ids.iter().find(|p| e.logical(**p) == t && !e.is_gone(e.root(**p).find(**p).unwrap())).unwrap();
    let moves: &[&[(&str, i32)]] = &[&[("Two", -1)], &[("Two", 1)], &[("Three", -1)], &[("One", 1)], &[("Three", -1), ("Three", -1)], &[("Two", -1), ("Three", -1)], &[("One", 1), ("Two", 1)], &[("One", 1), ("One", 1), ("Three", -1)], &[("Two", 1), ("Two", -1)]];
    for m in moves {
        let go = |tracks: bool| {
            let mut e = open(&bytes_of(&xml));
            e.doc.track_changes = tracks;
            for (t, d) in *m {
                let (s, id) = (e.start(), title(&e, t));
                let s = e.move_chapter((s, s), id, *d).unwrap();
                assert_eq!((e.logical(s.0.p), s.0.i), (t.to_string(), 0), "{m:?}");
                assert_eq!(s.0.p, title(&e, t), "{m:?}");
            }
            e
        };
        let plain = texts(&go(false));
        for accept in [true, false] {
            let mut e = go(true);
            let s = e.start();
            e.resolve_all_changes((s, s), accept).unwrap();
            assert!(!e.doc.has_changes, "{m:?}");
            assert_eq!(texts(&e), if accept { plain.clone() } else { texts(&open(&bytes_of(&xml))) }, "{m:?} {accept}");
        }
        let mut e = go(true);
        m.iter().for_each(|_| _ = e.undo(false));
        assert_eq!(texts(&e), texts(&open(&bytes_of(&xml))), "{m:?}");
    }
}
/// The same with chapters inside others, several moves one after the other, and text typed and deleted between them.
#[test]
fn chapters_moved_at_random_with_changes() {
    // With a table at the end, an empty paragraph goes after it.
    let texts = |e: &Editor| {
        let mut v = e.ids.iter().map(|p| e.logical(*p)).collect::<Vec<_>>();
        v.pop_if(|t| t.is_empty());
        v
    };
    let live = |e: &Editor| e.ids.iter().copied().filter(|p| !e.is_gone(e.root(*p).find(*p).unwrap())).collect::<Vec<_>>();
    let n: u64 = std::env::var("CHAPTERS").ok().and_then(|n| n.parse().ok()).unwrap_or(150);
    for seed in 0..n {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |m: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) as usize % m
        };
        let mut xml = p(&r("front"));
        for i in 0..4 + next(5) {
            let more = ["", "<w:pageBreakBefore/>", "<w:keepNext/>"][next(3)];
            xml += &pp(&format!("{more}<w:outlineLvl w:val=\"{}\"/>", next(3)), &r(&format!("T{i}")));
            (0..next(3)).for_each(|k| xml += &p(&r(&format!("b{i}{k}"))));
            if next(4) == 0 {
                xml += &table(1, &[cell("", &p(&r(&format!("c{i}"))))]);
            }
        }
        xml += &p(&r("end"));
        let steps: Vec<[usize; 3]> = (0..1 + next(5)).map(|_| [next(6), next(100), next(2)]).collect();
        let go = |tracks: bool| {
            let mut e = open(&bytes_of(&xml));
            e.doc.track_changes = tracks;
            let mut done = vec![];
            for [what, k, d] in &steps {
                let v = live(&e);
                let q = v[k % v.len()];
                let (s, end) = (TextPos { p: q, i: 0 }, TextPos { p: q, i: e.logical(q).chars().count() as u32 });
                let ok = match what {
                    0..=3 => e.move_chapter((s, s), q, *d as i32 * 2 - 1).is_ok(),
                    4 => e.write((end, end), "+", &[]).is_ok(),
                    _ => end.i > 1 && e.delete((s, TextPos { p: q, i: 1 })).is_ok(),
                };
                done.push(ok);
            }
            (e, done)
        };
        let before = texts(&open(&bytes_of(&xml)));
        let (plain, did) = go(false);
        let (e, did_too) = go(true);
        // What is told apart by its place is not the same one once something was refused in only one of them, nor
        // are places counted alike with a letter struck out.
        let alike = did == did_too && steps.iter().all(|s| s[0] != 5);
        for accept in [true, false] {
            let mut e = open(&{ let mut e = go(true).0; e.bytes().unwrap() });
            let s = e.start();
            e.resolve_all_changes((s, s), accept).unwrap();
            if !accept {
                assert_eq!(texts(&e), before, "{seed} {steps:?} rejected");
            } else if alike {
                assert_eq!(texts(&e), texts(&plain), "{seed} {steps:?} accepted");
            }
        }
        let mut e = e;
        while e.undo(false).is_some() {}
        assert_eq!(texts(&e), before, "{seed} {steps:?} undone");
    }
}
/// Other programs would leave the field there, with nothing around it to say that it goes.
#[test]
fn a_simple_field_struck_out_goes_with_its_instruction() {
    for typed in ["", "x"] {
        let mut e = open(&bytes_of(&bodies().into_iter().find(|b| b.0 == "simple field").unwrap().1));
        e.doc.track_changes = true;
        let s = (at(&e, 0, 0), at(&e, 0, e.len(e.ids[0])));
        if typed.is_empty() { e.delete(s).unwrap() } else { keys(&mut e, s, typed).unwrap() };
        let (mut left, mut struck, mut new) = (0, 0, 0);
        e.tree.root.walk(&mut |x| match x.local() {
            "fldSimple" | "instrText" => left += 1,
            "del" => x.walk(&mut |y| struck += matches!(y.local(), "fldChar" | "delInstrText") as usize),
            // Not inside the field.
            "ins" => x.walk(&mut |y| new += y.is("t") as usize),
            _ => {}
        });
        assert_eq!((left, struck, new), (0, 4, typed.len()), "{typed}");
    }
}
/// What ends a cell, or goes before a table, has to stay: with its mark deleted or inserted, other
/// programs leave there an empty paragraph.
#[test]
fn the_last_paragraph_of_a_cell_keeps_its_mark() {
    let cell = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:tcPr/>{}{}</w:tc></w:tr></w:tbl>{}", p(&r("a")), p(&r("b")), p(&r("c")));
    let mut e = open(&bytes_of(&cell));
    e.doc.track_changes = true;
    let s = at(&e, 0, 0);
    e.move_paragraphs((s, s), false).unwrap();
    assert_eq!(marked_paragraphs(&e), ["a del", "b ins", "a", "c"]);
    for (accept, now) in [(true, ["b", "a", "c"]), (false, ["a", "b", "c"])] {
        e.resolve_all_changes((s, s), accept).unwrap();
        assert_eq!(marked_paragraphs(&e), now);
        e.undo(false);
    }
}
#[test]
fn a_table_made_of_text_goes_before_what_was_there() {
    let mut e = open(&bytes_of(&[p(&r("a")), p(&r("b")), p(&r("c"))].concat()));
    e.doc.track_changes = true;
    let s = (at(&e, 0, 0), at(&e, 1, 1));
    e.text_to_table(s, "\t", false).unwrap();
    let body: Vec<String> = e.tree.root.child("body").unwrap().elems().map(|x| x.local().to_string()).collect();
    assert_eq!(body, ["tbl", "p", "p", "p", "sectPr"]);
    assert_eq!(marked_paragraphs(&e)[2..], ["a del", "b del", "c"]);
}
#[test]
fn a_rejected_comment_leaves_no_marks() {
    let name = "comment and bookmark in a word";
    let mut e = open(&bytes_of(&bodies().into_iter().find(|b| b.0 == name).unwrap().1));
    let marks = |e: &Editor| {
        let mut n = 0;
        e.tree.root.walk(&mut |x| n += matches!(x.local(), "commentRangeStart" | "commentRangeEnd" | "commentReference") as usize);
        n
    };
    let was = marks(&e);
    e.doc.track_changes = true;
    let s = at(&e, 0, 0);
    let all = (s, at(&e, 0, e.len(e.ids[0])));
    (edits().into_iter().find(|x| x.name == "duplicate").unwrap().make)(&mut e, all).unwrap();
    assert_eq!(marks(&e), 2 * was);
    e.resolve_all_changes((s, s), false).unwrap();
    assert_eq!(marks(&e), was);
}
/// LibreOffice does not delete a text with its format changed too.
#[test]
fn a_struck_out_text_has_no_change_of_format() {
    for first in [true, false] {
        let [marked, accepted, rejected] = after("words", true, |e| {
            let s = (at(e, 0, 4), at(e, 0, 6));
            let bold = |e: &mut Editor| e.format_value(s, &[CharFormat::Bold(true)]).map(drop);
            if first {
                bold(e)?;
            }
            e.delete(s)?;
            if !first {
                bold(e)?;
            }
            let mut n = 0;
            e.tree.root.walk(&mut |x| if x.is("del") { x.walk(&mut |y| n += y.is("rPrChange") as usize) });
            assert_eq!(n, 0, "{first}");
            Ok(s)
        });
        assert_eq!(accepted[0].replace("  ", " "), "P the ab", "{marked:?}");
        assert_eq!(rejected, untouched("words"));
    }
}
/// The format has no links inside what is inserted, and LibreOffice loses their text when it accepts.
#[test]
fn a_link_goes_out_of_what_somebody_inserted() {
    for i in [2, 3] {
        let mut e = open(&bytes_of(&bodies().into_iter().find(|b| b.0 == "text of others").unwrap().1));
        let s = at(&e, 0, i);
        e.set_link((s, s), "https://example.com", "link").unwrap();
        let mut n = (0, 0);
        e.tree.root.walk(&mut |x| {
            n.0 += x.is("hyperlink") as usize;
            n.1 += (matches!(x.local(), "ins" | "del") && { let mut h = false; x.walk(&mut |y| h |= y.is("hyperlink")); h }) as usize;
        });
        assert_eq!(n, (1, 0), "{i}");
        e.resolve_all_changes((s, s), true).unwrap();
        assert!(seen(&e, Level::Text)[0].contains("link"));
    }
}
#[test]
fn cells_pasted_at_the_end_of_a_paragraph_leave_its_end_alone() {
    let mut e = open(&bytes_of(&[p(&r("a")), p(&r("b"))].concat()));
    e.doc.track_changes = true;
    let make = edits().into_iter().find(|x| x.name == "paste cells").unwrap().make;
    let s = at(&e, 0, 1);
    make(&mut e, (s, s)).unwrap();
    let v = marked_paragraphs(&e);
    assert_eq!((&v[0][..], &v[v.len() - 2][..], &v[v.len() - 1][..]), ("a", " ins", "b"));
}
/// A document with its cells: the widths of the columns, and of each cell what it covers and says.
fn grid_of(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    e.tree.root.walk(&mut |x| {
        let val = |n: &str, a: &str| x.child("tcPr").and_then(|q| q.child(n)).and_then(|s| s.attr(a)).unwrap_or_default();
        match x.local() {
            "gridCol" => v.push(x.attr("w").unwrap_or_default()),
            "tr" => v.push("row".into()),
            "tc" => {
                let mut t = String::new();
                x.walk(&mut |y| if matches!(y.local(), "t" | "delText") { t += &y.text() });
                v.push(format!("{t} {} {}", val("gridSpan", "val"), val("tcW", "w")).trim_end().replace("  ", " "));
            }
            "tblGridChange" | "tcPrChange" | "cellIns" | "cellDel" => v.push(x.local().into()),
            _ => {}
        }
    });
    v
}
/// What the edits of the columns leave accepting and rejecting, all together and from the list.
#[test]
fn columns_are_recorded_with_their_widths() {
    let doc = || open(&bytes_of(&bodies().into_iter().find(|b| b.0 == "merged cells").unwrap().1));
    // Those without a cell across.
    for (name, places) in [("column after", [1, 2, 4, 6]), ("no column", [1, 2, 6, 6])] {
        let make = edits().into_iter().find(|x| x.name == name).unwrap().make;
        for k in places {
            let edited = |tracks: bool| {
                let mut e = doc();
                e.doc.track_changes = tracks;
                let s = at(&e, k, 0);
                make(&mut e, (s, s)).map(|_| e)
            };
            let (plain, was) = (grid_of(&edited(false).unwrap()), grid_of(&doc()));
            for (accept, right) in [(true, &plain), (false, &was)] {
                let mut e = edited(true).unwrap();
                let s = (e.start(), e.start());
                let v = e.list_changes();
                assert_eq!(v.iter().map(|c| c.of).collect::<Vec<_>>(), [ChangeOf::Column], "{name} {k}: {v:?}");
                e.resolve_changes(s, &v, accept).unwrap();
                assert_eq!(&grid_of(&e), right, "{name} {k} {accept}, from the list");
                assert!(!e.doc.has_changes);
                e.undo(false).unwrap();
                assert_eq!(e.list_changes().len(), v.len());
                e.resolve_all_changes(s, accept).unwrap();
                assert_eq!(&grid_of(&e), right, "{name} {k} {accept}");
            }
        }
    }
}
/// LibreOffice takes the whole column of an inserted or deleted cell, and with it the text of a cell
/// that goes across: there only the text is marked.
#[test]
fn a_column_under_a_merged_cell_loses_no_text() {
    let make = |name: &str| edits().into_iter().find(|x| x.name == name).unwrap().make;
    for name in ["column after", "no column"] {
        let mut e = open(&bytes_of(&bodies().into_iter().find(|b| b.0 == "merged cells").unwrap().1));
        e.doc.track_changes = true;
        let s = at(&e, 3, 0);
        let s = make(name)(&mut e, (s, s)).unwrap();
        assert!(std::mem::take(&mut e.unrecorded) == (name == "column after"));
        assert!(!grid_of(&e).iter().any(|x| x.starts_with("cell") || x.ends_with("Change")));
        let all = |e: &Editor| e.ids.iter().map(|p| e.logical(*p)).collect::<String>();
        assert_eq!(all(&e), "abcdefg");
        if name == "no column" {
            // Once the text is gone, the column can go.
            e.resolve_all_changes(s, true).unwrap();
            assert_eq!(all(&e), "abcefg");
            let s = at(&e, 3, 0);
            make(name)(&mut e, (s, s)).unwrap();
            assert!(e.unrecorded);
            assert_eq!(grid_of(&e)[..2], ["2000", "2000"]);
            assert_eq!((grid_of(&e)[2].as_str(), all(&e).as_str()), ("row", "abcefg"));
        }
    }
}
#[test]
fn a_marked_column_is_not_merged_with_others() {
    let two = |a: &str, b: &str| [cell("", &p(&r(a))), cell("", &p(&r(b)))].concat();
    for removes in [true, false] {
        let mut e = open(&bytes_of(&[table(2, &[two("a", "b"), two("c", "d")]), p(&r("e"))].concat()));
        e.doc.track_changes = true;
        let s = at(&e, 1, 0);
        e.table(s, true, removes).unwrap();
        // The deleted one is the second; the inserted one goes after it.
        let (from, last) = if removes { (0, 3) } else { (1, 5) };
        let across = (at(&e, from, 0), at(&e, from + 1, 0));
        assert!(e.merge_cells(across).is_err());
        assert!(e.merge_cells((across.0, at(&e, last, 0))).is_err());
        // Down the column nothing is lost.
        e.merge_cells((at(&e, 0, 0), at(&e, if removes { 2 } else { 3 }, 1))).unwrap();
        e.undo(false);
        e.resolve_all_changes(across, true).unwrap();
        assert!(e.merge_cells((at(&e, 0, 0), at(&e, 1, 0))).is_ok());
    }
}
/// With the cursor in one of its cells, each column is decided apart.
#[test]
fn a_column_of_somebody_else_is_decided_alone() {
    let mark = |kind: &str, who: &str| format!("<w:{kind} w:id=\"5\" w:author=\"{who}\"/>");
    let row = |a: &str| [cell("", &p(&r(a))), cell(&mark("cellIns", "Ana"), &p(&by("ins", "Ana", &r("x")))), cell(&mark("cellDel", "Luis"), &p(&by("del", "Luis", &r("y"))))].concat();
    let body = format!("{}{}", table(3, &[row("a"), row("b")]), p(&r("c")));
    for (k, accept, right) in [
        (1, true, "2000 2000 2000 row a|x|y cellDel| row b|x|y cellDel|"),
        (4, false, "2000 2000 row a|y cellDel| row b|y cellDel|"),
        (2, true, "2000 2000 row a|x cellIns| row b|x cellIns|"),
        (5, false, "2000 2000 2000 row a|x cellIns|y row b|x cellIns|y"),
    ] {
        let mut e = open(&bytes_of(&body));
        assert_eq!(e.list_changes().iter().map(|c| (c.of, c.author.clone(), c.text.clone())).collect::<Vec<_>>(), [(ChangeOf::Column, "Ana".into(), "x x".into()), (ChangeOf::Column, "Luis".into(), "y y".to_string())]);
        let s = at(&e, k, 0);
        e.decide((s, s), accept).unwrap();
        let seen = grid_of(&e).join(" ").replace(" 2000 cell", " cell");
        let flat = |t: &str| t.replace('|', " ").split_whitespace().filter(|w| *w != "2000").collect::<Vec<_>>().join(" ");
        assert_eq!(flat(&seen), flat(right), "{k} {accept}");
        assert_eq!(e.tree.root.child("body").unwrap().child("tbl").unwrap().child("tblGrid").unwrap().elems().count(), right.matches("2000").count());
        assert_eq!(e.list_changes().len(), 1);
    }
}
/// The only change there is can be a format: it is listed, and found going to the next one.
#[test]
fn a_change_of_only_the_format_of_a_paragraph_is_found() {
    let change = "<w:jc w:val=\"center\"/><w:pPrChange w:id=\"1\" w:author=\"Ana\"><w:pPr/></w:pPrChange>";
    let e = open(&bytes_of(&[p(&r("a")), pp(change, &r("b"))].concat()));
    assert_eq!(e.list_changes().len(), 1);
    assert_eq!(e.next_change(e.start(), 1).map(|s| s.0.p), Some(e.ids[1]));
    let mut e = open(&bytes_of(&[p(&r("a")), p(&r("b"))].concat()));
    e.doc.track_changes = true;
    let s = at(&e, 1, 0);
    (edits().into_iter().find(|x| x.name == "centre").unwrap().make)(&mut e, (s, s)).unwrap();
    assert_eq!(e.list_changes().len(), 1);
}
#[test]
fn the_looks_of_a_cell_are_recorded() {
    for (accept, right) in [(true, 1), (false, 0)] {
        let mut e = open(&bytes_of(&bodies().into_iter().find(|b| b.0 == "merged cells").unwrap().1));
        e.doc.track_changes = true;
        let s = at(&e, 3, 0);
        let look = |c: u32| CellProps { shading: Some(Some(c)), ..Default::default() };
        e.cell_props((s, s), &look(0xFF)).unwrap();
        // Another one on top is still the same change.
        e.cell_props((s, s), &look(0xFF00)).unwrap();
        e.turn_cell_text((s, s), 1).unwrap();
        // What says how it was goes last.
        let mut last = vec![];
        e.tree.root.walk(&mut |x| if x.child("tcPrChange").is_some() { last.push(x.elems().last().unwrap().local().to_string()) });
        assert_eq!(last, ["tcPrChange"]);
        let v = e.list_changes();
        assert_eq!(v.iter().map(|c| (c.kind, c.of)).collect::<Vec<_>>(), [(ChangeKind::Format, ChangeOf::Table)]);
        e.resolve_changes((s, s), &v, accept).unwrap();
        let mut n = (0, 0);
        e.tree.root.walk(&mut |x| {
            n.0 += (x.is("shd") && x.attr("fill").as_deref() == Some("00FF00")) as usize;
            n.1 += (x.local().ends_with("PrChange") || x.is("textDirection") && !accept) as usize;
        });
        assert_eq!(n, (right, 0));
        assert!(!e.doc.has_changes);
    }
}
/// Without going through all the others for each one.
#[test]
fn many_comments_are_accepted_and_rejected() {
    let n = 20_000;
    let one = |i: usize, w: &str| {
        let who = "w:author=\"Ana\" w:date=\"2026-01-02T03:04:05Z\"";
        let t = if w == "del" { "delText" } else { "t" };
        format!(
            "<w:p><w:pPr><w:rPr><w:{w} w:id=\"{i}\" {who}/></w:rPr></w:pPr><w:commentRangeStart w:id=\"{i}\"/><w:{w} w:id=\"{i}\" {who}><w:r><w:{t}>a</w:{t}></w:r></w:{w}><w:commentRangeEnd w:id=\"{i}\"/><w:{w} w:id=\"{i}\" {who}><w:r><w:commentReference w:id=\"{i}\"/></w:r></w:{w}></w:p>"
        )
    };
    for w in ["del", "ins"] {
        let body: String = (0..n).map(|i| one(i, w)).chain([p(&r("z"))]).collect();
        let bytes = bytes_of(&body);
        for accept in [true, false] {
            let mut e = open(&bytes);
            let s = (e.start(), e.start());
            let t = testdir::CpuTimer::start();
            e.resolve_all_changes(s, accept).unwrap();
            let t = t.elapsed();
            let mut left = 0;
            e.tree.root.walk(&mut |x| left += x.is("commentRangeStart") as usize);
            assert_eq!(left, if (w == "ins") == accept { n } else { 0 });
            assert!(t.as_secs() < 5, "{w} {accept}: {t:?}");
        }
    }
}
/// What stays of each paragraph goes to the one they are joined into, once.
#[test]
fn many_paragraphs_are_joined() {
    let n = 20_000;
    let who = "w:author=\"Ana\" w:date=\"2026-01-02T03:04:05Z\"";
    for (w, text) in [("del", "delText"), ("ins", "t"), ("del", ""), ("ins", "")] {
        let one = |i: usize| {
            let t = if text.is_empty() { r("a") } else { format!("<w:{w} w:id=\"{i}\" {who}><w:r><w:{text}>a</w:{text}></w:r></w:{w}>") };
            format!("<w:p><w:pPr><w:rPr><w:{w} w:id=\"{i}\" {who}/></w:rPr></w:pPr><w:bookmarkStart w:id=\"{i}\" w:name=\"b{i}\"/>{t}<w:bookmarkEnd w:id=\"{i}\"/></w:p>")
        };
        let mut e = open(&bytes_of(&(0..n).map(one).chain([p(&r("z"))]).collect::<String>()));
        let s = (e.start(), e.start());
        let t = testdir::CpuTimer::start();
        e.resolve_all_changes(s, w == "del").unwrap();
        let t = t.elapsed();
        let mut names = vec![];
        e.tree.root.walk(&mut |x| if x.is("bookmarkStart") { names.extend(x.attr("name")) });
        // Those on text that is accepted as deleted go with it.
        assert_eq!(names, (0..if text == "delText" { 0 } else { n }).map(|i| format!("b{i}")).collect::<Vec<_>>());
        assert_eq!(e.ids.len(), 1);
        assert!(t.as_secs() < 5, "{w} {text}: {t:?}");
    }
}
/// Moves or sorts some paragraphs of a document of a thousand pages, to count what it takes.
#[test]
#[ignore]
fn work_in_a_long_document() {
    let body: String = (0..12_000).map(|i| p(&r(&format!("{i} {}", "some words of a line of text ".repeat(9))))).collect();
    let mut e = open(&bytes_of(&body));
    e.doc.track_changes = true;
    let what = std::env::var("DO").unwrap_or_default();
    for k in 0..10 {
        let s = at(&e, 5000 + 20 * k, 0);
        let to = at(&e, 5002 + 20 * k, 1);
        match &what[..] {
            "move" => drop(e.move_paragraphs((s, s), true).unwrap()),
            "sort" => drop(e.sort_paragraphs((s, to), &SortBy { keys: vec![(None, true)], ..Default::default() }).unwrap()),
            _ => {}
        }
    }
}
/// What is written in the result of a field is lost when it is worked out again.
#[test]
fn nothing_is_typed_into_a_field_just_inserted() {
    for name in ["caption", "date", "page number", "page count", "field", "reference"] {
        let Some(edit) = edits().into_iter().find(|x| x.name == name) else { continue };
        for tracks in [false, true] {
            // What is typed after it, before the text that is there or in its place.
            for (own, away, with) in [("", 0, "Q"), ("z: t", 0, "Q"), ("z: t", 4, "Q"), ("z: t", 4, "QQ Q"), ("z: t", 4, "Q\tQ"), ("z: t", 3, "Q"), ("z: t", 1, "Q")] {
                for apart in [false, true] {
                    let mut e = open(&bytes_of(&format!("{}{}", p(&format!("<w:bookmarkStart w:id=\"70\" w:name=\"sitio\"/>{}<w:bookmarkEnd w:id=\"70\"/>", r("ab"))), p(&r("c")))));
                    e.doc.track_changes = tracks;
                    let s = at(&e, 0, 2);
                    let s = (edit.make)(&mut e, (s, s)).unwrap();
                    // Where the field of that paragraph ends.
                    let place = |e: &Editor| {
                        e.ids.iter().find_map(|q| {
                            let (_, _, x) = e.place(*q).ok()?;
                            let f = e.fonts(*q);
                            let c = fields(&x).into_iter().next()?;
                            runs(&f).filter(|(_, y)| c.inside.contains(&y.id)).map(|(a, y)| TextPos { p: *q, i: a + y.len }).last()
                        })
                    };
                    let Some(end) = place(&e) else { panic!("{name}: {s:?}") };
                    let rest = e.len(end.p);
                    e.write((end, TextPos { p: end.p, i: rest }), "", &[]).unwrap();
                    keys(&mut e, (end, end), own).unwrap();
                    let from = TextPos { p: end.p, i: end.i + own.len() as u32 - away };
                    let to = TextPos { p: end.p, i: end.i + own.len() as u32 };
                    let s = if apart {
                        e.write((from, to), "", &[]).unwrap()
                    } else {
                        (from, to)
                    };
                    if with.contains('\t') { e.write(s, with, &[]).unwrap() } else { keys(&mut e, s, with).unwrap() };
                    let x = e.place(end.p).unwrap().2;
                    let said = format!("{name} {tracks} {own:?} {away} {with:?} {apart}: {}", e.logical(end.p));
                    let mut n = 0;
                    x.walk(&mut |t| if t.is("t") { n += t.text().matches('Q').count() });
                    assert_eq!(n, with.matches('Q').count(), "{said}");
                    for c in fields(&x) {
                        x.walk(&mut |t| assert!(!(t.is("t") && c.inside.contains(&t.id) && t.text().contains('Q')), "{said}"));
                    }
                    let mut end = String::new();
                    x.walk(&mut |t| if t.is("t") { end += &t.text() });
                    assert!(end.replace(' ', "").ends_with(&format!("{}{}", &own[..own.len() - away as usize], with).replace([' ', '\t'], "")), "{said} {end}");
                }
            }
        }
    }
}
/// Nor in a link just inserted, as without tracking.
#[test]
fn nothing_is_typed_into_a_link_just_inserted() {
    for tracks in [false, true] {
        let mut e = open(&bytes_of(&p(&r("ab"))));
        e.doc.track_changes = tracks;
        let s = at(&e, 0, 2);
        let s = e.set_link((s, s), "http://a.es", "link").unwrap();
        let mut end = s.1;
        end.i = e.len(end.p);
        let s = keys(&mut e, (end, end), "xy").unwrap();
        keys(&mut e, (TextPos { p: s.1.p, i: s.1.i - 1 }, s.1), "z").unwrap();
        let x = e.place(end.p).unwrap().2;
        let (mut all, mut linked) = (String::new(), String::new());
        x.walk(&mut |t| if t.is("t") { all += &t.text() });
        x.walk(&mut |h| if h.is("hyperlink") { h.walk(&mut |t| if t.is("t") { linked += &t.text() }) });
        assert_eq!((all.as_str(), linked.as_str()), ("ablinkxz", "link"), "{tracks}");
    }
}
/// What is typed over a link that was chosen is all in it, and what comes after moving is not.
#[test]
fn a_link_written_over_goes_on_being_it() {
    for tracks in [false, true] {
        let mut e = open(&bytes_of(&p(&r("ab"))));
        let s = at(&e, 0, 2);
        let s = e.set_link((s, s), "http://a.es", "link").unwrap();
        let id = s.1.p;
        e.doc.track_changes = tracks;
        let mut s = (TextPos { p: id, i: 2 }, TextPos { p: id, i: 6 });
        for c in ["ñ", "u", " ", "v"] {
            s = e.write(s, c, &[]).unwrap();
        }
        e.cursor_left();
        e.write(s, "z", &[]).unwrap();
        let x = e.place(id).unwrap().2;
        let mut linked = String::new();
        x.walk(&mut |h| if h.is("hyperlink") { h.walk(&mut |t| if t.is("t") { linked += &t.text() }) });
        assert_eq!(linked, "ñu v", "{tracks}");
        e.undo(false);
        e.undo(false);
        assert!(e.logical(id).starts_with("ablink"), "{tracks}: {}", e.logical(id));
    }
}
/// What follows a link has the letters there were before it, in its paragraph and in the next one.
#[test]
fn after_a_link_the_format_goes_on() {
    let big = "<w:rPr><w:b/><w:sz w:val=\"40\"/></w:rPr>";
    for (rpr, own) in [("", vec![]), (big, vec!["b", "sz"])] {
        for tracks in [false, true] {
            for enter in [false, true] {
                let mut e = open(&bytes_of(&p(&format!("<w:r>{rpr}<w:t>ab</w:t></w:r>"))));
                e.doc.track_changes = tracks;
                let s = at(&e, 0, 2);
                let s = e.set_link((s, s), "http://a.es", "link").unwrap();
                let end = TextPos { p: s.1.p, i: e.len(s.1.p) };
                let s = if enter { e.split((end, end)).unwrap() } else { (end, end) };
                keys(&mut e, s, "xy").unwrap();
                let mut looks = vec![];
                e.tree.root.walk(&mut |r| {
                    let mut t = String::new();
                    r.elems().filter(|t| t.is("t")).for_each(|x| t += &x.text());
                    if r.is("r") && t.contains('x') {
                        looks.push(r.child("rPr").map(|q| q.elems().map(|x| x.local().to_string()).collect::<Vec<_>>()).unwrap_or_default());
                    }
                });
                assert_eq!(looks, [own.clone()], "{rpr} {tracks} {enter}");
            }
        }
    }
}
/// Deleting it whole again, from its end or from its start, leaves the paragraphs beside it as they were.
#[test]
fn a_caption_that_is_deleted_again_leaves_no_style() {
    for back in [true, false] {
        let mut e = open(&bytes_of(&[p(&r("a")), p(&r("b"))].concat()));
        e.doc.track_changes = true;
        let before = e.tree.write();
        let s = at(&e, 0, 1);
        let s = e.insert_caption((s, s), "Figura", "pie").unwrap();
        let s = e.write((TextPos { i: 0, ..s.1 }, s.1), "", &[]).unwrap();
        let s = e.delete_forward(s.1, if back { -1 } else { 1 }, false).unwrap();
        assert_eq!(String::from_utf8_lossy(&e.tree.write()), String::from_utf8_lossy(&before), "{back}");
        assert_eq!(e.logical(s.1.p), if back { "a" } else { "b" });
        assert_eq!(s.1.i, back as u32);
    }
}
#[test]
fn captions_after_a_rejected_one_have_their_number_again() {
    let mut e = open(&bytes_of(&[p(&r("a")), p(&r("b"))].concat()));
    let s = at(&e, 1, 0);
    e.insert_caption((s, s), "Figura", "two").unwrap();
    let was = seen(&e, Level::Text);
    e.doc.track_changes = true;
    let s = at(&e, 0, 0);
    e.insert_caption((s, s), "Figura", "one").unwrap();
    e.resolve_all_changes((s, s), false).unwrap();
    assert_eq!(seen(&e, Level::Text), was);
}
#[test]
fn notes_dates_and_page_numbers_are_recorded() {
    for name in ["footnote", "date", "page number"] {
        let make = edits().into_iter().find(|x| x.name == name).unwrap().make;
        let [marked, _, rejected] = after("words", true, |e| {
            let s = at(e, 0, 1);
            make(e, (s, s))
        });
        assert!(marked.concat().contains("<ins>"), "{name}: {marked:?}");
        assert_eq!(rejected, untouched("words"), "{name}");
    }
}
#[test]
fn the_paragraph_mark_somebody_else_inserted_is_still_theirs() {
    // The mark of the first one is of Ana: rejecting, there is one paragraph less, joined or not.
    let [_, accepted, rejected] = after("marks of others", true, |e| {
        let s = at(e, 0, 1);
        e.delete_forward(s, 1, false)
    });
    assert_eq!(rejected, untouched("marks of others"));
    assert!(accepted[0].starts_with("P ab"), "{accepted:?}");
    // Not tracked, her mark goes, and the one that stays is not hers.
    let [_, accepted, rejected] = after("marks of others", false, |e| {
        let s = at(e, 0, 1);
        e.delete_forward(s, 1, false)
    });
    assert_eq!((&accepted[0][..], &accepted[1][..]), ("P abc", "P d"));
    assert_eq!(rejected[0], "P ab");
}
#[test]
fn what_replaces_a_struck_out_text_is_not_struck_out() {
    // «de» is deleted by Ana; without tracking.
    let [marked, accepted, _] = after("text of others", false, |e| {
        let s = (at(e, 0, 3), at(e, 0, 5));
        keys(e, s, "xy")
    });
    assert!(accepted[0].contains("xy"), "{marked:?} {accepted:?}");
}
/// Word divides words like that: what replaces them goes where they were, and not at the end.
#[test]
fn what_replaces_a_word_in_several_runs_goes_in_its_place() {
    let mut n = 7u32;
    let mut dice = |k: usize| {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (n >> 16) as usize % k
    };
    for k in 0..200 {
        let v: Vec<&str> = (0..8).map(|_| ["a", "b", "ab", " a", "ba ", "aa"][dice(6)]).collect();
        let len = v.concat().len();
        let from = dice(len);
        let to = from + 1 + dice(len - from);
        let bytes = bytes_of(&p(&v.iter().map(|s| r(s)).collect::<String>()));
        let [tracked, plain] = [true, false].map(|tracks| {
            let mut e = open(&bytes);
            e.doc.track_changes = tracks;
            let s = (at(&e, 0, from as u32), at(&e, 0, to as u32));
            if k % 2 == 0 {
                keys(&mut e, s, "xyz").unwrap();
            } else {
                let _ = e.replace(["aa", "ab", "a b", "baa"][k / 2 % 4], "xy", None, s);
            }
            let s = (e.start(), e.start());
            e.resolve_all_changes(s, true).unwrap();
            e.logical(e.ids[0])
        });
        assert_eq!(tracked, plain, "{v:?} {from}..{to}");
    }
}
/// A long table with a column inserted by somebody: going to the next change looks once at all of it.
#[test]
fn long_table_with_a_column() {
    let n = 4_000;
    let mark = "<w:cellIns w:id=\"5\" w:author=\"Ana\"/>";
    let row = [cell("", &p(&r("a"))), cell(mark, &p(&by("ins", "Ana", &r("x")))), cell("", &p(&r("b")))].concat();
    let body = format!("{}{}{}", table(3, &vec![row; n]), p(&by("ins", "Ana", &r("end"))), p(&r("c")));
    let mut e = open(&bytes_of(&body));
    let t = testdir::CpuTimer::start();
    assert_eq!(e.list_changes().len(), 2);
    let s = e.start();
    let first = e.next_change(s, 1).unwrap();
    let last = e.next_change(first.1, 1).unwrap();
    assert_eq!((last.0.p, last), (at(&e, 3 * n, 0).p, e.next_change(s, -1).unwrap()));
    let k = at(&e, 3 * n / 2 + 1, 0);
    e.decide((k, k), true).unwrap();
    assert_eq!(e.list_changes().len(), 1);
    assert!(t.elapsed().as_secs() < 3, "{:?}", t.elapsed());
}
