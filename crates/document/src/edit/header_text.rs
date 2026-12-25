//! The header or the footer of a section as lines of text in three zones (left, centre and
//! right), to type it in a dialog.
use super::*;

/// The fields a zone can hold, each one a single character of its text.
pub const PAGE: char = '\u{E000}';
pub const PAGES: char = '\u{E001}';
pub const DATE: char = '\u{E002}';
pub const TIME: char = '\u{E003}';
pub const FILE: char = '\u{E004}';
const FIELDS: [(char, &str); 5] = [(PAGE, "PAGE"), (PAGES, "NUMPAGES"), (DATE, "DATE"), (TIME, "TIME"), (FILE, "FILENAME")];

const MAX_LINES: usize = 50;
const MAX_ZONE: usize = 4000;

/// Text of a header or footer: left, centre and right, with a line break between lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderText {
    pub zones: [String; 3],
    /// It has something these zones cannot hold, such as a picture or a table.
    pub more: bool,
}
impl HeaderText {
    pub fn is_empty(&self) -> bool {
        self.zones.iter().all(|z| z.trim().is_empty())
    }
}

/// The pages of a section that a header or footer is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pages {
    /// All of them, or the odd ones if the even ones have their own.
    #[default]
    Usual,
    First,
    Even,
}
impl Pages {
    pub(super) fn name(self) -> &'static str {
        ["default", "first", "even"][self as usize]
    }
    /// Whether a reference with this type is for them.
    pub(super) fn are(self, kind: Option<&str>) -> bool {
        kind.unwrap_or("default") == self.name()
    }
}

/// The zone text goes to after a tab, from the stops of the paragraph: the next one that is not
/// a left stop.
fn zone_after(tabs: &[TabStop], n: usize) -> Option<usize> {
    match tabs.get(n).map(|t| t.kind) {
        Some(Align::Center) => Some(1),
        Some(Align::Right) => Some(2),
        _ => None,
    }
}

/// The format of some letters, without what other programs add in their own namespaces.
fn plain_format(x: &Elem, prefix: &str, o: &mut String) {
    if x.prefix() != prefix {
        return;
    }
    *o += &format!("<w:{}", x.local());
    for (k, v) in x.attributes() {
        if let Some(k) = k.strip_prefix(prefix).and_then(|k| k.strip_prefix(':')) {
            *o += &format!(" w:{k}=\"{}\"", ooxml::tree::escape(&v));
        }
    }
    *o += ">";
    x.elems().for_each(|h| plain_format(h, prefix, o));
    *o += &format!("</w:{}>", x.local());
}

impl Editor {
    fn story_blocks(&self, p: u32, footer: bool, pages: Pages) -> Option<&Vec<Block>> {
        let s = self.doc.sections.get(self.section_of(p))?;
        (if footer { &s.footers } else { &s.headers })[pages as usize].as_deref()
    }
    /// The usual header or footer of the section of a paragraph.
    pub fn header_text(&self, p: u32, footer: bool) -> HeaderText {
        self.header_text_of(p, footer, Pages::Usual)
    }
    /// That of a kind of page.
    pub fn header_text_of(&self, p: u32, footer: bool, pages: Pages) -> HeaderText {
        let mut h = HeaderText::default();
        let mut lines: Vec<[String; 3]> = vec![];
        for b in self.story_blocks(p, footer, pages).into_iter().flatten() {
            let Block::Paragraph(p) = b else {
                h.more = true;
                continue;
            };
            let first = match p.prop.align {
                Align::Center => 1,
                Align::Right => 2,
                _ => 0,
            };
            let (mut zone, mut tab) = (first, 0);
            let mut line: [String; 3] = Default::default();
            h.more |= p.mark.is_some();
            for x in &p.chunks {
                match &x.content {
                    RunContent::Text(s) => line[zone].push_str(s),
                    RunContent::PageNum => line[zone].push(PAGE),
                    RunContent::PageCount => line[zone].push(PAGES),
                    RunContent::Field(f) => match f.kind {
                        crate::fields::LiveField::Date { time, .. } => line[zone].push(if time { TIME } else { DATE }),
                        crate::fields::LiveField::FileName { .. } => line[zone].push(FILE),
                        crate::fields::LiveField::PageAt { after: 0, .. } => line[zone].push(PAGE),
                        crate::fields::LiveField::PageTotal(_) => line[zone].push(PAGES),
                        _ => {
                            h.more = true;
                            line[zone].push_str(&f.cached);
                        }
                    },
                    RunContent::Tab => {
                        match zone_after(&p.prop.tabs, tab).filter(|z| first == 0 && *z > zone) {
                            Some(z) => zone = z,
                            None => {
                                h.more = true;
                                line[zone].push(' ');
                            }
                        }
                        tab += 1;
                    }
                    RunContent::LineBreak => {
                        lines.push(std::mem::take(&mut line));
                        (zone, tab) = (first, 0);
                    }
                    _ => h.more = true,
                }
            }
            lines.push(line);
        }
        h.zones = std::array::from_fn(|z| {
            let v: Vec<&str> = lines.iter().map(|l| l[z].as_str()).collect();
            v.join("\n").trim_end().to_string()
        });
        h
    }
    /// Puts this text as the usual header or footer of the section at the cursor. The letters
    /// and the style are those of the one there was.
    pub fn set_header_text(&mut self, sel: Selection, footer: bool, h: &HeaderText) -> R<Selection> {
        self.set_header_text_of(sel, footer, Pages::Usual, h)
    }
    /// That of a kind of page. One that had nothing gets the letters and the style of the usual one.
    pub fn set_header_text_of(&mut self, sel: Selection, footer: bool, pages: Pages, h: &HeaderText) -> R<Selection> {
        let p = sel.1.p;
        let width = self.doc.sections.get(self.section_of(p)).map_or(451., |s| s.width - s.margin[1] - s.margin[3]);
        let zones: [Vec<&str>; 3] = h.zones.each_ref().map(|z| z.trim_end().split('\n').collect());
        let count = zones.iter().map(Vec::len).max().unwrap_or(1).min(MAX_LINES);
        // How each paragraph there is looks: its style, its own stops and its first letters.
        let mut looks: Vec<(String, Vec<TabStop>, String)> = vec![];
        let had = !self.header_text_of(p, footer, pages).is_empty();
        for b in self.story_blocks(p, footer, if had { pages } else { Pages::Usual }).into_iter().flatten().take(MAX_LINES) {
            let Block::Paragraph(q) = b else { continue };
            let x = (q.id != 0).then(|| self.root(q.id).find(q.id)).flatten();
            let style = x.and_then(|x| x.child("pPr")?.child("pStyle")?.attr("val")).unwrap_or_default();
            let mut letters = String::new();
            let mut format = None;
            if let Some(x) = x {
                x.walk(&mut |r| {
                    if format.is_none() && r.is("r") && r.elems().any(|t| matches!(t.local(), "t" | "fldChar")) {
                        format = Some(r.child("rPr"));
                    }
                });
            }
            if let Some(r) = format.flatten() {
                plain_format(r, &self.pre, &mut letters);
            }
            looks.push((style, q.prop.tabs.clone(), letters));
        }
        // The date and the time go on being written as they were.
        let mut pictures = [None, None];
        // And the numbers of the pages, in their format.
        let mut numbers: [Option<String>; 2] = [None, None];
        for b in self.story_blocks(p, footer, if had { pages } else { Pages::Usual }).into_iter().flatten() {
            let Block::Paragraph(q) = b else { continue };
            for x in &q.chunks {
                if let RunContent::Field(f) = &x.content {
                    if let crate::fields::LiveField::Date { picture: Some(s), time } = &f.kind {
                        pictures[*time as usize].get_or_insert_with(|| s.replace(['"', '\\'], ""));
                    }
                    if let Some(i) = f.page_instruction() {
                        numbers[matches!(f.kind, crate::fields::LiveField::PageTotal(_)) as usize].get_or_insert(i);
                    }
                }
            }
        }
        let language = self.language_here(sel.1);
        let [date, time] = pictures;
        let pictures = [date.unwrap_or_else(|| crate::fields::default_picture(&language, false)), time.unwrap_or_else(|| crate::fields::default_picture(&language, true))];
        let mut body = String::new();
        for i in 0..count {
            let line = zones.each_ref().map(|z| z.get(i).copied().unwrap_or("").trim_end_matches('\r'));
            let (style, stops, letters) = looks.get(i).or(looks.last()).cloned().unwrap_or_default();
            let used = line.map(|z| !z.is_empty());
            let single = used.iter().filter(|u| **u).count() <= 1;
            let mut prop = String::new();
            if !style.is_empty() {
                prop += &format!("<w:pStyle w:val=\"{}\"/>", ooxml::tree::escape(&style));
            }
            // The lines of a header go together, as Word's style for it has them.
            let spacing = if style.is_empty() { "<w:spacing w:before=\"0\" w:after=\"0\"/>" } else { "" };
            let twips = |v: f32| (v * 20.).round() as i32;
            if !single {
                let ours = [twips(width / 2.), twips(width)];
                prop += "<w:tabs>";
                for t in stops.iter().map(|t| twips(t.pos)).filter(|t| !ours.contains(t)) {
                    prop += &format!("<w:tab w:val=\"clear\" w:pos=\"{t}\"/>");
                }
                if used[1] {
                    prop += &format!("<w:tab w:val=\"center\" w:pos=\"{}\"/>", ours[0]);
                } else if stops.iter().any(|t| twips(t.pos) == ours[0]) {
                    prop += &format!("<w:tab w:val=\"clear\" w:pos=\"{}\"/>", ours[0]);
                }
                prop += &format!("<w:tab w:val=\"right\" w:pos=\"{}\"/></w:tabs>{spacing}<w:jc w:val=\"left\"/>", ours[1]);
            } else {
                let k = used.iter().position(|u| *u).unwrap_or(0);
                prop += &format!("{spacing}<w:jc w:val=\"{}\"/>", ["left", "center", "right"][k]);
            }
            body += &format!("<w:p><w:pPr>{prop}</w:pPr>");
            for (z, s) in line.iter().enumerate() {
                if !single && z > 0 && used[z] {
                    body += &format!("<w:r>{letters}<w:tab/></w:r>");
                }
                runs_of(s, &letters, &pictures, &numbers, &mut body);
            }
            body += "</w:p>";
        }
        self.put_header(sel, footer, pages, &body)
    }
    /// The first paragraph of each section.
    pub(super) fn section_starts(&self) -> Vec<u32> {
        let first = |b: &[Block]| {
            let mut id = 0;
            crate::paragraphs(b, &mut |p| if id == 0 { id = p.id });
            id
        };
        self.doc.sections.iter().map(|s| first(&s.blocks)).filter(|p| *p != 0).collect()
    }
    /// Whether all the sections, of which there are several, show the same header or footer.
    pub fn same_header_everywhere(&self, footer: bool, pages: Pages) -> Option<bool> {
        let v: Vec<HeaderText> = self.section_starts().iter().map(|p| self.header_text_of(*p, footer, pages)).collect();
        (v.len() > 1).then(|| v.windows(2).all(|w| w[0] == w[1]))
    }
    /// Like `set_header_text`, in every section: one takes it from the one before unless its
    /// lines are of another width.
    pub fn set_header_everywhere(&mut self, sel: Selection, footer: bool, h: &HeaderText) -> R<Selection> {
        self.set_header_everywhere_of(sel, footer, Pages::Usual, h)
    }
    /// That of a kind of page.
    pub fn set_header_everywhere_of(&mut self, sel: Selection, footer: bool, pages: Pages, h: &HeaderText) -> R<Selection> {
        let width = |e: &Self, p: u32| e.doc.sections.get(e.section_of(p)).map_or(0., |s| s.width - s.margin[1] - s.margin[3]);
        let mut last = None;
        for p in self.section_starts() {
            let at = TextPos { p, i: 0 };
            let w = Some(width(self, p));
            if w == last {
                self.inherit_header((at, at), footer, pages)?;
            } else {
                self.set_header_text_of((at, at), footer, pages, h)?;
                last = w;
            }
        }
        Ok(sel)
    }
}

/// The runs of a line of a zone. `pictures`, how the date and the time are written; `numbers`, the
/// instructions of the page number and of how many there are, if they are not the plain ones.
fn runs_of(s: &str, letters: &str, pictures: &[String; 2], numbers: &[Option<String>; 2], o: &mut String) {
    let mut text = String::new();
    let flush = |text: &mut String, o: &mut String| {
        if !text.is_empty() {
            *o += &format!("<w:r>{letters}<w:t xml:space=\"preserve\">{}</w:t></w:r>", ooxml::tree::escape(text));
            text.clear();
        }
    };
    for c in s.chars().take(MAX_ZONE) {
        if let Some((_, instr)) = FIELDS.iter().find(|f| f.0 == c) {
            flush(&mut text, o);
            let mark = |k: &str| format!("<w:r>{letters}<w:fldChar w:fldCharType=\"{k}\"/></w:r>");
            *o += &mark("begin");
            let picture = match c {
                DATE => format!(" \\@ \"{}\"", pictures[0]),
                TIME => format!(" \\@ \"{}\"", pictures[1]),
                _ => String::new(),
            };
            let own = match c {
                PAGE => numbers[0].clone(),
                PAGES => numbers[1].clone(),
                _ => None,
            };
            let instr = own.unwrap_or_else(|| format!(" {instr}{picture} "));
            *o += &format!("<w:r>{letters}<w:instrText xml:space=\"preserve\">{}</w:instrText></w:r>", ooxml::tree::escape(&instr));
            *o += &format!("{}<w:r>{letters}<w:t>1</w:t></w:r>{}", mark("separate"), mark("end"));
        } else if !c.is_control() {
            text.push(c);
        }
    }
    flush(&mut text, o);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> Editor {
        Editor::new(crate::blank::template().write().unwrap()).unwrap()
    }
    fn text(v: [&str; 3]) -> HeaderText {
        HeaderText { zones: v.map(String::from), more: false }
    }

    /// Changing the words of a footer leaves its page numbers in the format they had.
    #[test]
    fn page_numbers_keep_their_format() {
        let mut e = editor();
        let at = (TextPos { p: e.section_starts()[0], i: 0 }, TextPos { p: e.section_starts()[0], i: 0 });
        let body = [" PAGE \\* ROMAN ", " NUMPAGES \\* roman "].map(|i| format!("<w:fldSimple w:instr=\"{i}\"><w:r><w:t>I</w:t></w:r></w:fldSimple>")).concat();
        e.put_header(at, true, Pages::Usual, &format!("<w:p>{body}</w:p>")).unwrap();
        let mut h = e.header_text(at.0.p, true);
        assert_eq!((h.zones[0].as_str(), h.more), (format!("{PAGE}{PAGES}").as_str(), false));
        h.zones[0].insert_str(0, "Hoja ");
        e.set_header_text(at, true, &h).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let names: Vec<String> = q.names().filter(|n| n.starts_with("word/")).map(String::from).collect();
        let x: String = names.iter().map(|n| String::from_utf8_lossy(&q.part(n).unwrap()).into_owned()).collect();
        assert!(x.contains(" PAGE \\* ROMAN <") && x.contains(" NUMPAGES \\* roman <") && x.contains("Hoja "), "{x}");
    }
    #[test]
    fn several_lines_in_three_zones() {
        let mut e = editor();
        let s = e.start();
        let page = format!("Página {PAGE} de {PAGES}");
        for h in [text(["Instituto\nCurso 2026", "Física & Química", &format!("{page}\n{DATE}")]), text(["", &page, ""]), text(["", "", "Una\nDos"]), text(["A", "", "B"]), text(["", "", ""])] {
            for footer in [false, true] {
                e.set_header_text((s, s), footer, &h).unwrap();
                assert_eq!(e.header_text(s.p, footer), h);
            }
        }
        let b = e.bytes().unwrap();
        assert!(Editor::new(b).is_ok());
    }

    /// From the last section it reaches them all; one of another width has its own.
    #[test]
    fn in_every_section() {
        let mut e = editor();
        let s = e.start();
        let s = e.write((s, s), "uno", &[]).unwrap();
        let s = e.section_break(s).unwrap();
        let s = e.write(s, "dos", &[]).unwrap();
        let s = e.section_break(s).unwrap();
        assert_eq!(e.same_header_everywhere(true, Pages::Usual), Some(true));
        let of = |e: &Editor| e.section_starts().iter().map(|p| e.header_text(*p, true).zones[1].clone()).collect::<Vec<_>>();
        e.set_header_text(s, true, &text(["", "a", ""])).unwrap();
        assert_eq!((of(&e), e.same_header_everywhere(true, Pages::Usual)), (vec!["".into(), "".into(), "a".into()], Some(false)));
        e.set_header_everywhere(s, true, &text(["", "b", ""])).unwrap();
        assert_eq!((of(&e), e.same_header_everywhere(true, Pages::Usual)), (vec!["b".to_string(); 3], Some(true)));
        let mut p = PageSetup::from_section(&e.doc.sections[2]);
        (p.width, p.height) = (p.height, p.width);
        e.page_format(s, &p).unwrap();
        e.set_header_everywhere(s, true, &text(["x", "c", ""])).unwrap();
        assert_eq!(of(&e), vec!["c".to_string(); 3]);
        assert_eq!(e.tree.root.to_node().child("body").map(|b| format!("{b:?}").matches("footerReference").count()), Some(2));
    }

    /// The date is written as in the language of the text, and one there already is stays as it was.
    #[test]
    fn dates_as_their_language_writes_them() {
        for (l, written) in [("de-DE", "DATE \\@ \"dd.MM.yyyy\""), ("en-US", "DATE \\@ \"M/d/yyyy\""), ("en-GB", "DATE \\@ \"dd/MM/yyyy\"")] {
            let mut q = crate::blank::template();
            q.set("word/document.xml", format!("<w:document xmlns:w=\"{W}\"><w:body><w:p><w:r><w:rPr><w:lang w:val=\"{l}\"/></w:rPr><w:t>a</w:t></w:r></w:p><w:sectPr/></w:body></w:document>").into_bytes());
            let mut e = Editor::new(q.write().unwrap()).unwrap();
            let s = e.start();
            e.set_header_text((s, s), false, &text([&DATE.to_string(), "", ""])).unwrap();
            e.insert_field_of_kind((s, s), super::super::FieldKind::Date, 1, 1).unwrap();
            let all = |e: &mut Editor| {
                let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
                let names: Vec<String> = q.names().map(|n| n.to_string()).filter(|n| n.starts_with("word/")).collect();
                names.iter().map(|n| String::from_utf8_lossy(&q.part(n).unwrap()).replace("&quot;", "\"")).collect::<String>()
            };
            assert_eq!(all(&mut e).matches(written).count(), 2, "{l}");
        }
        let mut e = editor();
        let s = e.start();
        e.put_header((s, s), false, Pages::Usual, "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>DATE \\@ \"d MMMM yyyy\"</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>").unwrap();
        let mut h = e.header_text(s.p, false);
        h.zones[0].push('!');
        e.set_header_text((s, s), false, &h).unwrap();
        let Some(Block::Paragraph(p)) = e.story_blocks(s.p, false, Pages::Usual).and_then(|v| v.first()) else { panic!() };
        assert!(p.chunks.iter().any(|c| matches!(&c.content, RunContent::Field(f) if matches!(&f.kind, crate::fields::LiveField::Date { picture: Some(x), .. } if x == "d MMMM yyyy"))));
    }

    /// Editing it again keeps the letters it had.
    #[test]
    fn letters_stay() {
        let mut e = editor();
        let s = e.start();
        e.put_header((s, s), false, Pages::Usual, "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"40\"/></w:rPr><w:t>Acta</w:t></w:r></w:p>").unwrap();
        let mut h = e.header_text(s.p, false);
        assert_eq!(h, text(["", "Acta", ""]));
        h.zones[1] = "Acta 2\nde la junta".into();
        e.set_header_text((s, s), false, &h).unwrap();
        for b in e.story_blocks(s.p, false, Pages::Usual).unwrap() {
            let Block::Paragraph(p) = b else { panic!() };
            assert!(p.chunks.iter().all(|c| c.prop.bold && c.prop.size == 20.));
        }
    }

    /// The even pages start with what all of them had, in each section with its own, and each kind of
    /// page is changed alone.
    #[test]
    fn each_kind_of_page_has_its_own() {
        let mut e = editor();
        let s = e.start();
        let s = e.write((s, s), "uno", &[]).unwrap();
        let s = e.section_break(s).unwrap();
        let starts = e.section_starts();
        let at = |k: usize| (TextPos { p: starts[k], i: 0 }, TextPos { p: starts[k], i: 0 });
        for (k, t) in ["a", "b"].iter().enumerate() {
            e.set_header_text(at(k), true, &text(["", t, ""])).unwrap();
        }
        e.even_and_odd_headers(s, true).unwrap();
        e.title_page(at(0), true).unwrap();
        let of = |e: &Editor, pages: Pages| [0, 1].map(|k| e.header_text_of(starts[k], true, pages).zones[1].clone());
        assert_eq!((of(&e, Pages::Usual), of(&e, Pages::Even)), (["a".into(), "b".into()], ["a".into(), "b".into()]));
        e.set_header_text_of(at(1), true, Pages::Even, &text(["", "par", ""])).unwrap();
        e.set_header_text_of(at(0), true, Pages::First, &text(["", "portada", ""])).unwrap();
        assert_eq!((of(&e, Pages::Usual), of(&e, Pages::Even)), (["a".into(), "b".into()], ["a".into(), "par".into()]));
        assert_eq!(of(&e, Pages::First)[0], "portada");
        let e = Editor::new(e.bytes().unwrap()).unwrap();
        assert!(e.doc.even_and_odd_headers && e.doc.sections[0].title_page);
        assert_eq!(e.header_text_of(e.section_starts()[1], true, Pages::Even).zones[1], "par");
    }

    /// LibreOffice writes a distance of zero when there is no header.
    #[test]
    fn a_first_header_is_not_at_the_edge_of_the_paper() {
        let of = |m: &str| {
            let mut q = crate::blank::template();
            q.set("word/document.xml", format!("<w:document xmlns:w=\"{W}\"><w:body><w:p/><w:sectPr><w:pgMar w:top=\"1134\" w:bottom=\"2000\" {m}/></w:sectPr></w:body></w:document>").into_bytes());
            let mut e = Editor::new(q.write().unwrap()).unwrap();
            let s = (e.start(), e.start());
            for footer in [false, true] {
                e.set_header_text(s, footer, &HeaderText::default()).unwrap();
            }
            let v = (e.doc.sections[0].header_dist, e.doc.sections[0].footer_dist);
            // One that is already there stays where it is put.
            e.page_format(s, &PageSetup { header_dist: 0., ..PageSetup::from_section(&e.doc.sections[0]) }).unwrap();
            e.set_header_text(s, false, &HeaderText::default()).unwrap();
            assert_eq!(e.doc.sections[0].header_dist, 0.);
            v
        };
        assert_eq!(of("w:header=\"0\" w:footer=\"0\""), (28.35, 35.4));
        assert_eq!(of("w:header=\"300\" w:footer=\"400\""), (15., 20.));
    }
}
