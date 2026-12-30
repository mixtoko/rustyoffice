//! Cross-references, indexes and citations: what they are called in each format.
use super::docx_read::sequence_name;
use super::dom::{xml_escape, E, H};
use super::model::*;
use ooxml::bibliography as bib;
use ooxml::toc_entry::{self, Entries, Part};
use ooxml::word_fields::words;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

// ---------- Word ----------

/// `REF`, `PAGEREF`, `NOTEREF` and `CITATION`.
pub fn word_field(instr: &str) -> Option<Field> {
    let w = words(instr);
    let kind = w.first()?.to_ascii_uppercase();
    if kind == "CITATION" {
        return bib::parse_citation(instr).map(Field::Citation);
    }
    let target = w[1..].iter().find(|x| !x.starts_with('\\'))?.clone();
    let has = |k: &str| w.iter().any(|x| x.eq_ignore_ascii_case(k));
    let show = match kind.as_str() {
        _ if has("\\p") => RefShow::Direction,
        "PAGEREF" => RefShow::Page,
        "NOTEREF" => return Some(Field::NoteRef(target)),
        "REF" if has("\\w") => RefShow::FullNumber,
        "REF" if has("\\r") => RefShow::Number,
        "REF" if has("\\n") => RefShow::LastNumber,
        "REF" => RefShow::Text,
        _ => return None,
    };
    Some(Field::Ref { target, show })
}
/// The instruction of one of those fields, not escaped.
pub fn word_instruction(f: &Field) -> Option<String> {
    let name = |s: &str| if s.contains(' ') { format!("\"{s}\"") } else { s.to_string() };
    Some(match f {
        Field::Citation(c) => format!(" {} ", bib::citation_instruction(c)),
        Field::NoteRef(t) => format!(" NOTEREF {} \\h ", name(t)),
        Field::Ref { target, show } => {
            let (kind, extra) = match show {
                RefShow::Text => ("REF", ""),
                RefShow::Page => ("PAGEREF", ""),
                RefShow::Number => ("REF", " \\r"),
                RefShow::FullNumber => ("REF", " \\w"),
                RefShow::LastNumber => ("REF", " \\n"),
                RefShow::Direction => ("REF", " \\p"),
            };
            format!(" {kind} {}{extra} \\h ", name(target))
        }
        _ => return None,
    })
}
/// The index a field makes, if it makes one, and whether it has letter headings.
pub fn word_index(instr: &str) -> Option<Index> {
    let first = instr.split_whitespace().next()?;
    let mut x = Index::default();
    if first.eq_ignore_ascii_case("INDEX") {
        x.letters = instr.contains("\\h");
        return Some(x);
    }
    if first.eq_ignore_ascii_case("BIBLIOGRAPHY") {
        x.kind = IndexKind::Bibliography;
        return Some(x);
    }
    if !first.eq_ignore_ascii_case("TOC") {
        return None;
    }
    let w = words(instr);
    let pos = |k: &str| w.iter().position(|x| x.eq_ignore_ascii_case(k));
    let after = |k: &str| pos(k).and_then(|i| w.get(i + 1)).filter(|x| !x.starts_with('\\'));
    if let Some(n) = after("\\c").or(after("\\a")).and_then(|n| sequence_name(n)) {
        x.kind = IndexKind::Figures(n);
        return Some(x);
    }
    let list: Vec<&str> = after("\\t").map(|s| s.split([',', ';']).map(str::trim).collect()).unwrap_or_default();
    let (entries, pages) = Entries::from_word(instr);
    x.kind = IndexKind::Contents {
        entries,
        within: toc_entry::within(instr),
        levels: ooxml::word_fields::toc_levels(instr),
        links: pos("\\h").is_some(),
        pages,
        styles: list.chunks(2).filter_map(|c| Some((c.first()?.to_string(), c.get(1)?.parse::<u8>().ok()?.clamp(1, 9)))).take(50).collect(),
        marks: ooxml::word_fields::TocMarks::read(instr),
    };
    Some(x)
}
/// The instruction of an index and the gallery of its content control. The alphabetical one only has
/// it for its title, that Word would take away inside of the field.
pub fn index_instruction(x: &Index) -> (String, Option<&'static str>) {
    let titled = (!x.title.is_empty()).then_some("Index");
    match &x.kind {
        IndexKind::Alphabetical if x.letters => (" INDEX \\h \"A\" \\e \", \" ".into(), titled),
        IndexKind::Alphabetical => (" INDEX \\e \", \" ".into(), titled),
        IndexKind::Bibliography => (" BIBLIOGRAPHY ".into(), Some("Bibliographies")),
        IndexKind::Other(_) => (String::new(), None),
        IndexKind::Figures(n) => (format!(" TOC \\h \\z \\c \"{n}\" "), Some("Table of Figures")),
        IndexKind::Contents { levels, links, pages, styles, marks, entries, within } => {
            let mut s = if *levels == 0 { " TOC".to_string() } else { format!(" TOC \\o \"1-{levels}\"") };
            s += &entries.switches(*pages);
            if let Some(n) = within {
                let _ = write!(s, " \\b \"{n}\"");
            }
            if *links {
                s += " \\h";
            }
            s += if *levels == 0 { " \\z " } else { " \\z \\u " };
            if !styles.is_empty() {
                let v: Vec<String> = styles.iter().map(|(n, l)| format!("{},{l}", n.replace(['"', ','], ""))).collect();
                let _ = write!(s, "\\t \"{}\" ", v.join(","));
            }
            if let Some(m) = marks {
                let _ = write!(s, "{} ", m.switches().trim_start());
            }
            (s, Some("Table of Contents"))
        }
    }
}
pub const GALLERIES: [&str; 4] = ["Table of Contents", "Table of Figures", "Bibliographies", "Index"];

/// The sequences of the captions, with the level of the heading whose number they carry and the sign
/// after it.
pub type Declared = BTreeMap<String, Option<(u8, char)>>;

/// The number of a chapter that starts here, what goes after it and the sequence of a caption, if ODF
/// can say them: the declaration of the sequence, one for all, has the level and the sign.
fn chapter_caption<'a>(ins: &'a [Ins], declared: &mut Declared) -> Option<(&'a str, char, &'a Sequence, &'a str, &'a PropC)> {
    let [Ins::Field { field: Field::ChapterNumber(level), text: above, .. }, Ins::Text { t, .. }, Ins::Field { field: Field::Sequence(s), text, pc }, ..] = ins else { return None };
    let mut c = t.chars();
    let sign = c.next().filter(|x| !x.is_alphanumeric() && c.next().is_none() && s.restart.is_some() && !text.contains(*x))?;
    // One without it, before, says nothing against it.
    let said = *declared.entry(s.name.clone()).or_default().get_or_insert((*level, sign));
    (said == (*level, sign)).then_some((above, sign, s, text, pc))
}
/// The numbers of chapters that ODF cannot say go as the fields that it does not have.
pub fn settle_chapters(ins: &mut Vec<Ins>, declared: &mut Declared) {
    for i in (0..ins.len()).rev() {
        let Ins::Field { field: Field::ChapterNumber(level), .. } = &ins[i] else { continue };
        let instr = format!("STYLEREF {level} \\s");
        if chapter_caption(&ins[i..], declared).is_some() {
            continue;
        }
        super::forms::as_other(ins, i, instr);
    }
}
/// Those that it can, as a single sequence. None if there are none.
pub fn join_chapters(ins: &[Ins], declared: &mut Declared) -> Option<Vec<Ins>> {
    if !ins.iter().any(|i| matches!(i, Ins::Field { field: Field::ChapterNumber(_), .. })) {
        return None;
    }
    let mut v: Vec<Ins> = Vec::with_capacity(ins.len());
    let mut i = 0;
    while i < ins.len() {
        if let Some((above, sign, s, text, pc)) = chapter_caption(&ins[i..], declared) {
            v.push(Ins::Field { field: Field::Sequence(s.clone()), text: format!("{above}{sign}{text}"), pc: pc.clone() });
            i += 3;
        } else {
            v.push(ins[i].clone());
            i += 1;
        }
    }
    Some(v)
}

// ---------- ODF: reading ----------

/// What `text:reference-format` asks for, if Word can.
fn odf_show(x: &E) -> Option<RefShow> {
    Some(match x.attr("text:reference-format").unwrap_or("page") {
        "text" => RefShow::Text,
        "page" => RefShow::Page,
        "number" => RefShow::Number,
        "number-all-superior" => RefShow::FullNumber,
        "number-no-superior" => RefShow::LastNumber,
        "direction" => RefShow::Direction,
        _ => return None,
    })
}
/// The part of a caption a `text:sequence-ref` shows, as the end of its bookmark's name.
fn caption_part(x: &E) -> Option<&'static str> {
    Some(match x.attr("text:reference-format").unwrap_or("page") {
        "value" => "n",
        "category-and-value" => "l",
        "caption" => "c",
        "text" | "page" | "direction" => "t",
        _ => return None,
    })
}
/// The notes and captions that references point at: ODF gives them names; Word wants bookmarks.
#[derive(Default)]
pub struct Pointed {
    notes: HashSet<String>,
    /// The sequences with the number of the chapter: its level and what goes after it.
    chapters: HashMap<String, (u8, char)>,
    captions: HashMap<String, HashSet<&'static str>>,
}
impl Pointed {
    pub fn read(content: &E) -> Pointed {
        fn walk(e: &E, p: &mut Pointed) {
            for x in e.elems() {
                match x.n.as_str() {
                    "text:sequence-decl" => {
                        let level = x.attr("text:display-outline-level").and_then(|l| l.parse().ok()).filter(|l| (1..=9).contains(l));
                        if let (Some(l), Some(n)) = (level, x.attr("text:name").and_then(sequence_name)) {
                            p.chapters.insert(n, (l, x.attr("text:separation-character").and_then(|c| c.chars().next()).unwrap_or('.')));
                        }
                    }
                    "text:note-ref" => {
                        p.notes.extend(x.attr("text:ref-name").map(String::from));
                    }
                    "text:sequence-ref" => {
                        if let (Some(n), Some(k)) = (x.attr("text:ref-name"), caption_part(x)) {
                            p.captions.entry(n.to_string()).or_default().insert(k);
                        }
                    }
                    _ => walk(x, p),
                }
            }
        }
        let mut p = Pointed::default();
        walk(content, &mut p);
        p
    }
    pub fn chapter_of(&self, sequence: &str) -> Option<(u8, char)> {
        self.chapters.get(sequence).copied()
    }
    /// The bookmark a note needs around its reference.
    pub fn note_mark(&self, note: &E) -> Option<String> {
        let id = note.attr("text:id").filter(|i| !i.starts_with(NOTE_ID) && self.notes.contains(*i))?;
        Some(note_bookmark(id))
    }
    /// A mark before the sequence of a caption, that `caption_marks` turns into bookmarks.
    pub fn sequence_mark(&self, seq: &E) -> Option<Ins> {
        let n = seq.attr("text:ref-name").filter(|n| self.captions.contains_key(*n))?;
        Some(Ins::BookmarkStart(format!("\u{1}{n}")))
    }
    pub fn caption_marks(&self, ins: &mut Vec<Ins>) {
        if self.captions.is_empty() {
            return;
        }
        while let Some((k, name)) = ins.iter().enumerate().find_map(|(k, i)| if let Ins::BookmarkStart(n) = i { Some((k, n.strip_prefix('\u{1}')?.to_string())) } else { None }) {
            ins.remove(k);
            let Some(parts) = self.captions.get(&name) else { continue };
            // With the number of the chapter and what goes after it.
            let wide = if matches!(ins.get(k), Some(Ins::Field { field: Field::ChapterNumber(_), .. })) { 3 } else { 1 };
            let mark = |p: &str| (Ins::BookmarkStart(format!("_RefSeq_{name}_{p}")), Ins::BookmarkEnd(format!("_RefSeq_{name}_{p}")));
            // From the end to the start, so that the positions hold.
            if parts.contains("c") {
                let mut at = k + wide;
                let separator = |c: char| matches!(c, ':' | '.' | ' ' | '-' | '–' | '—' | '\u{a0}');
                while let Some(i) = ins.get(at) {
                    match i {
                        Ins::Text { t, .. } if t.chars().all(separator) => {}
                        Ins::Text { .. } => break,
                        _ => {}
                    }
                    at += 1;
                }
                if let Some(Ins::Text { t, style, pc }) = ins.get(at).cloned() {
                    let cut = t.len() - t.trim_start_matches(separator).len();
                    if cut > 0 {
                        ins[at] = Ins::Text { t: t[cut..].into(), style: style.clone(), pc: pc.clone() };
                        ins.insert(at, Ins::Text { t: t[..cut].into(), style, pc });
                        at += 1;
                    }
                    let (a, b) = mark("c");
                    ins.push(b);
                    ins.insert(at, a);
                }
            }
            if parts.contains("t") {
                let (a, b) = mark("t");
                ins.push(b);
                ins.insert(0, a);
            }
            let k = if parts.contains("t") { k + 1 } else { k };
            let (n, l) = (parts.contains("n"), parts.contains("l"));
            if l {
                ins.insert(k + wide, mark("l").1);
            }
            if n {
                ins.insert(k + wide, mark("n").1);
                ins.insert(k, mark("n").0);
            }
            if l {
                ins.insert(0, mark("l").0);
            }
        }
    }
}
const NOTE_ID: &str = "ref_";
fn note_bookmark(id: &str) -> String {
    id.strip_prefix(NOTE_ID).map_or_else(|| format!("_RefNote_{id}"), String::from)
}
/// A cross-reference of ODF, if Word has one like it.
pub fn odf_field(x: &E) -> Option<Field> {
    let name = x.attr("text:ref-name")?;
    match x.n.as_str() {
        "text:bookmark-ref" | "text:reference-ref" => Some(Field::Ref { target: name.into(), show: odf_show(x)? }),
        "text:note-ref" => Some(match odf_show(x)? {
            RefShow::Text => Field::NoteRef(note_bookmark(name)),
            show @ (RefShow::Page | RefShow::Direction) => Field::Ref { target: note_bookmark(name), show },
            _ => return None,
        }),
        "text:sequence-ref" => {
            let show = match x.attr("text:reference-format") {
                Some("page") | None => RefShow::Page,
                Some("direction") => RefShow::Direction,
                _ => RefShow::Text,
            };
            Some(Field::Ref { target: format!("_RefSeq_{name}_{}", caption_part(x)?), show })
        }
        _ => None,
    }
}
/// The source a `text:bibliography-mark` holds, and its citation.
pub fn odf_citation(x: &E, d: &mut Doc) -> Option<bib::Citation> {
    let s = bib::from_odf(&|k| x.attr(&format!("text:{k}")).map(String::from))?;
    let mut s = s;
    // These two may be ours.
    s.more.retain(|(k, v)| !(*k == "custom4" && v.starts_with(TAG) || *k == "custom5" && v.starts_with("p. ")));
    if let Some(t) = x.attr("text:custom4").and_then(|t| t.strip_prefix(TAG)).filter(|t| !t.is_empty()) {
        s.tag = t.chars().take(200).collect();
    }
    let pages = x.attr("text:custom5").and_then(|t| t.strip_prefix("p. ")).unwrap_or("").to_string();
    let tag = s.tag.clone();
    if d.sources.len() < bib::MAX_SOURCES && !d.sources.iter().any(|y| y.tag == tag) {
        d.sources.push(s);
    }
    Some(bib::Citation { items: vec![(tag, pages)] })
}
/// The kind of an index element of ODF.
pub fn odf_index(c: &E) -> Option<Index> {
    let mut x = Index::default();
    x.kind = match c.n.as_str() {
        "text:alphabetical-index" => {
            x.letters = c.child("text:alphabetical-index-source").and_then(|x| x.attr("text:alphabetical-separators").or(x.attr("text:alphabetic-separators"))) == Some("true");
            IndexKind::Alphabetical
        }
        "text:illustration-index" | "text:table-index" => {
            let s = c.child(&format!("{}-source", c.n))?;
            // Those that list the objects by their names, and not by their captions, are not in Word.
            match s.attr("text:caption-sequence-name").filter(|_| s.attr("text:use-caption") != Some("false")).and_then(sequence_name) {
                Some(n) => IndexKind::Figures(n),
                None => super::index_source::kind(c)?,
            }
        }
        "text:object-index" | "text:user-index" => super::index_source::kind(c)?,
        "text:bibliography" => IndexKind::Bibliography,
        "text:table-of-content" => {
            let s = c.child("text:table-of-content-source")?;
            let t: Vec<&E> = s.children("text:table-of-content-entry-template").collect();
            let any = |k: &str| t.is_empty() || t.iter().any(|t| t.child(k).is_some());
            let pages = any("text:index-entry-page-number");
            let mut entries: Vec<Vec<Part>> = vec![];
            for l in 1..=9u8 {
                let own = t.iter().find(|t| t.attr("text:outline-level").and_then(|n| n.parse().ok()) == Some(l)).map(|t| entry_parts(t)).filter(|v| !v.is_empty());
                entries.push(own.or(entries.last().cloned()).unwrap_or_else(|| toc_entry::usual(pages)));
            }
            let within = (s.attr("text:index-scope") == Some("chapter")).then(|| toc_entry::CHAPTER.to_string());
            let mut styles = vec![];
            if s.attr("text:use-index-source-styles") == Some("true") {
                for l in s.children("text:index-source-styles") {
                    let n = l.attr("text:outline-level").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 9);
                    styles.extend(l.children("text:index-source-style").filter_map(|y| y.attr("text:style-name")).take(50).map(|y| (super::odt_read::decode(y), n)));
                }
            }
            let deep = s.attr("text:outline-level").and_then(|n| n.parse::<u8>().ok()).unwrap_or(9).clamp(1, 9);
            let levels = if s.attr("text:use-outline-level") == Some("false") { 0 } else { deep };
            // While there is something marked (`index_source::unmarked`).
            let marks = (s.attr("text:use-index-marks") != Some("false")).then_some(ooxml::word_fields::TocMarks { name: None, levels: [1, deep] });
            IndexKind::Contents { levels, marks, links: any("text:index-entry-link-start"), pages, styles, entries: Entries::new(entries), within }
        }
        _ => return None,
    };
    Some(x)
}

/// What the entries of a level are made of.
fn entry_parts(t: &E) -> Vec<Part> {
    let part = |x: &E| {
        Some(match x.n.as_str() {
            "text:index-entry-chapter" => Part::Number,
            "text:index-entry-text" => Part::Text,
            "text:index-entry-page-number" => Part::Page,
            "text:index-entry-tab-stop" => match x.attr("style:position").and_then(length).filter(|_| x.attr("style:type") != Some("right")) {
                Some(at) => Part::Stop((at * 20.).round().clamp(1., 31_680.) as u16),
                None => Part::Tab,
            },
            "text:index-entry-span" => Part::Say(x.text().chars().filter(|c| !c.is_control()).take(100).collect()),
            _ => return None,
        })
    };
    t.elems().take(40).filter_map(part).filter(|p| *p != Part::Say(String::new())).take(20).collect()
}

// ---------- ODF: writing ----------

/// The notes `NOTEREF` fields point at: their bookmark and whether they are endnotes.
pub fn pointed_notes(d: &Doc) -> HashMap<String, bool> {
    let mut wanted = HashSet::new();
    let mut m = HashMap::new();
    for s in &d.sections {
        let stories = [&s.page.header, &s.page.footer].into_iter().flat_map(|h| [&h.normal, &h.first_line, &h.even_pages]).flatten();
        for b in std::iter::once(&s.blocks).chain(stories) {
            each_paragraph(b, &mut |p| {
                for i in &p.ins {
                    if let Ins::Field { field: Field::NoteRef(n), .. } = i {
                        wanted.insert(n.clone());
                    }
                }
            });
        }
    }
    if wanted.is_empty() {
        return m;
    }
    for s in &d.sections {
        each_paragraph(&s.blocks, &mut |p| {
            for (k, i) in p.ins.iter().enumerate() {
                if let Ins::Note { final_, .. } = i {
                    if let Some(n) = open_mark(&p.ins[..k], &|n| wanted.contains(n)) {
                        m.insert(n.to_string(), *final_);
                    }
                }
            }
        });
    }
    m
}
/// The first bookmark that is open after these pieces and passes the test.
fn open_mark<'a>(ins: &'a [Ins], is: &dyn Fn(&str) -> bool) -> Option<&'a str> {
    ins.iter().enumerate().find_map(|(k, i)| match i {
        Ins::BookmarkStart(n) if is(n) && !ins[k..].iter().any(|j| matches!(j, Ins::BookmarkEnd(m) if m == n)) => Some(n.as_str()),
        _ => None,
    })
}
pub fn note_id(before: &[Ins], notes: &HashMap<String, bool>) -> Option<String> {
    if notes.is_empty() {
        return None;
    }
    open_mark(before, &|n| notes.contains_key(n)).map(|n| xml_escape(&format!("{NOTE_ID}{n}")))
}
pub fn each_paragraph(b: &[Block], f: &mut dyn FnMut(&Paragraph)) {
    for x in b {
        match x {
            Block::P(p) => {
                f(p);
                for i in &p.ins {
                    match i {
                        Ins::Note { body, .. } => each_paragraph(body, f),
                        Ins::TextBox(b) => each_paragraph(&b.blocks, f),
                        Ins::Figure(b) => b.texts.iter().for_each(|t| each_paragraph(&t.1, f)),
                        _ => {}
                    }
                }
            }
            Block::T(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| each_paragraph(&c.blocks, f)),
            Block::Index(x) => {
                each_paragraph(&x.title, f);
                each_paragraph(&x.blocks, f);
            }
            Block::Open(_) | Block::Close(_) => {}
        }
    }
}
/// One of the fields of `word_field` in ODF, with its text; `None` for the others.
pub fn odf_xml(f: &Field, text: &str, d: &Doc, notes: &HashMap<String, bool>, around: &Around) -> Option<String> {
    let t = xml_escape(text);
    Some(match f {
        Field::Ref { target, show } => {
            let show = match show {
                RefShow::Text => "text",
                RefShow::Page => "page",
                RefShow::Number => "number",
                RefShow::FullNumber => "number-all-superior",
                RefShow::LastNumber => "number-no-superior",
                RefShow::Direction => "direction",
            };
            let tag = if d.is_reference_mark(target) { "reference-ref" } else { "bookmark-ref" };
            format!("<text:{tag} text:reference-format=\"{show}\" text:ref-name=\"{}\">{t}</text:{tag}>", xml_escape(target))
        }
        Field::NoteRef(n) => match notes.get(n) {
            Some(end) => format!("<text:note-ref text:note-class=\"{}\" text:reference-format=\"text\" text:ref-name=\"{NOTE_ID}{}\">{t}</text:note-ref>", if *end { "endnote" } else { "footnote" }, xml_escape(n)),
            None => t.into(),
        },
        Field::Citation(c) => {
            // A mark holds one source: the first one carries the text of them all, also as its
            // short name, which is what LibreOffice shows. The others are not seen.
            let shown = around.inside(text);
            let mut o = String::new();
            for (k, (tag, pages)) in c.items.iter().enumerate() {
                let s = d.sources.iter().find(|s| s.tag == *tag).cloned().unwrap_or_else(|| bib::Source { tag: tag.clone(), ..Default::default() });
                o += "<text:bibliography-mark";
                if k == 1 {
                    o.truncate(o.len() - "<text:bibliography-mark".len());
                    let _ = write!(o, "<text:span text:style-name=\"{HIDDEN}\"><text:bibliography-mark");
                }
                for (name, v) in bib::to_odf(&s) {
                    let v = match shown {
                        Some(t) if name == "identifier" && k == 0 && t != *tag => {
                            let _ = write!(o, " text:custom4=\"{TAG}{}\"", xml_escape(tag));
                            t.to_string()
                        }
                        _ => v,
                    };
                    let k = name;
                    let _ = write!(o, " text:{k}=\"{}\"", xml_escape(&v));
                }
                if !pages.is_empty() {
                    let _ = write!(o, " text:custom5=\"p. {}\"", xml_escape(pages));
                }
                let _ = write!(o, ">{}</text:bibliography-mark>", if k == 0 { t.as_ref() } else { "" });
            }
            if c.items.len() > 1 {
                o += "</text:span>";
            }
            o
        }
        _ => return None,
    })
}
/// What goes before and after the paragraphs of an index. `n` tells it from the others;
/// `style` gives the ODF name of a paragraph style of the document.
pub fn odf_index_around(x: &Index, name: &str, marked: bool, style: &dyn Fn(&str) -> Option<String>, renamed: &dyn Fn(&str, bool) -> Option<String>) -> (String, String) {
    let protected = x.source.as_ref().map_or("", |s| s.protected()).to_string() + if x.locked { " ro:locked=\"true\"" } else { "" };
    let title: String = x.title.iter().filter_map(|b| if let Block::P(p) = b { Some(p.text()) } else { None }).collect::<Vec<_>>().join(" ");
    if let Some((tag, source)) = x.source.as_ref().and_then(|s| s.written(x, &xml_escape(&title), renamed)) {
        return (format!("<text:{tag} text:name=\"{}\"{protected}>{source}<text:index-body>", xml_escape(name)), format!("</text:index-body></text:{tag}>"));
    }
    let title = |s: &str| format!("<text:index-title-template text:style-name=\"{s}\">{}</text:index-title-template>", xml_escape(&title));
    // The space before the page number is filled as in the entries there are.
    let fill = super::index_source::fill(x).unwrap_or(Some('.'));
    let entry = |links: bool, parts: &[Part]| {
        let mut o = String::new();
        if links {
            o += "<text:index-entry-link-start/>";
        }
        for p in parts {
            let _ = match p {
                Part::Number => write!(o, "<text:index-entry-chapter/>"),
                Part::Text => write!(o, "<text:index-entry-text/>"),
                Part::Page => write!(o, "<text:index-entry-page-number/>"),
                Part::Tab => write!(o, "<text:index-entry-tab-stop style:type=\"right\" style:leader-char=\"{}\"/>", xml_escape(&fill.unwrap_or(' ').to_string())),
                Part::Stop(at) => write!(o, "<text:index-entry-tab-stop style:type=\"left\" style:position=\"{}\" style:leader-char=\" \"/>", pt(f32::from(*at) / 20.)),
                Part::Say(s) => write!(o, "<text:index-entry-span>{}</text:index-entry-span>", xml_escape(s)),
            };
        }
        if links {
            o += "<text:index-entry-link-end/>";
        }
        o
    };
    let (tag, attrs, source) = match &x.kind {
        IndexKind::Alphabetical => {
            let mut o = title("Standard");
            o.push_str("<text:alphabetical-index-entry-template text:outline-level=\"separator\" text:style-name=\"Standard\"><text:index-entry-text/></text:alphabetical-index-entry-template>");
            for level in 1..=3 {
                let _ = write!(o, "<text:alphabetical-index-entry-template text:outline-level=\"{level}\" text:style-name=\"Standard\"><text:index-entry-text/><text:index-entry-span>, </text:index-entry-span><text:index-entry-page-number/></text:alphabetical-index-entry-template>");
            }
            ("alphabetical-index", format!(" text:alphabetical-separators=\"{}\" text:ignore-case=\"true\" text:combine-entries=\"true\"", x.letters), o)
        }
        IndexKind::Contents { levels, links, pages, styles, marks, entries, within } => {
            let mut o = title("Contents_20_Heading");
            // With no headings, down to what is marked.
            let deep = if *levels > 0 { *levels } else { marks.as_ref().map_or(9, |m| m.levels[1]) };
            for l in 1..=deep {
                let s = style(&format!("toc {l}")).unwrap_or_else(|| format!("Contents_20_{l}"));
                let _ = write!(o, "<text:table-of-content-entry-template text:outline-level=\"{l}\" text:style-name=\"{}\">{}</text:table-of-content-entry-template>", xml_escape(&s), entry(*links, &entries.of(usize::from(l) - 1, *pages)));
            }
            for (s, l) in styles {
                let _ = write!(o, "<text:index-source-styles text:outline-level=\"{l}\"><text:index-source-style text:style-name=\"{}\"/></text:index-source-styles>", xml_escape(&style(s).unwrap_or_else(|| s.clone())));
            }
            let headings = if *levels == 0 { " text:use-outline-level=\"false\"" } else { "" };
            let marked = if marked && marks.as_ref().is_none_or(|m| m.name.is_some()) { " text:use-index-marks=\"false\"" } else { "" };
            let scope = if within.is_some() { " text:index-scope=\"chapter\"" } else { "" };
            ("table-of-content", format!(" text:outline-level=\"{deep}\"{headings}{marked}{scope}{}", if styles.is_empty() { "" } else { " text:use-index-source-styles=\"true\"" }), o)
        }
        IndexKind::Figures(s) => {
            let o = format!("{}<text:illustration-index-entry-template text:style-name=\"Figure_20_Index_20_1\">{}</text:illustration-index-entry-template>", title("Figure_20_Index_20_Heading"), entry(true, &toc_entry::usual(true)).replace("<text:index-entry-chapter/>", ""));
            ("illustration-index", format!(" text:caption-sequence-name=\"{}\" text:caption-sequence-format=\"text\"", xml_escape(s)), o)
        }
        IndexKind::Bibliography => ("bibliography", String::new(), title("Bibliography_20_Heading")),
        // It always has its source (`index`).
        IndexKind::Other(tag) => (*tag, String::new(), title("Contents_20_Heading")),
    };
    (format!("<text:{tag} text:name=\"{}\"{protected}><text:{tag}-source{attrs}>{source}</text:{tag}-source><text:index-body>", xml_escape(name)), format!("</text:index-body></text:{tag}>"))
}
/// What an index is called if it has no name.
pub fn index_name(k: &IndexKind) -> &'static str {
    match k {
        IndexKind::Alphabetical => ooxml::word("Índice alfabético"),
        IndexKind::Bibliography => ooxml::word("Bibliografía"),
        _ => ooxml::word("Índice"),
    }
}
pub fn index_title(name: &str, body: &str) -> String {
    if body.is_empty() { String::new() } else { format!("<text:index-title text:name=\"{}_Head\">{body}</text:index-title>", xml_escape(name)) }
}
/// Sources nobody cites have no place in ODF.
pub fn warn_uncited(d: &mut Doc) {
    if d.sources.is_empty() {
        return;
    }
    let mut cited = HashSet::new();
    for s in &d.sections {
        each_paragraph(&s.blocks, &mut |p| {
            for i in &p.ins {
                if let Ins::Field { field: Field::Citation(c), .. } = i {
                    cited.extend(c.items.iter().map(|x| x.0.clone()));
                }
            }
        });
    }
    if d.sources.iter().any(|s| !cited.contains(&s.tag)) {
        d.warn("Las fuentes bibliográficas que no se citan no se guardan en ODT.");
    }
}
/// Before the short name of a source in `text:custom4`, when the citation has another text.
const TAG: &str = "tag: ";
/// The style of the marks that only hold a source.
pub const HIDDEN: &str = "Hidden_5f_source";
/// What goes around every citation. LibreOffice does not show the text of a citation but the
/// short name of its source between these two, one pair for the whole document.
pub enum Around {
    /// Numbers given in order of appearance.
    Numbered,
    Text(&'static str, &'static str),
}
impl Around {
    pub fn of(d: &Doc) -> Around {
        if d.citation_style == bib::Style::Ieee {
            return Around::Numbered;
        }
        let mut pairs = vec![("(", ")"), ("[", "]"), ("", "")];
        for s in &d.sections {
            each_paragraph(&s.blocks, &mut |p| {
                for i in &p.ins {
                    if let Ins::Field { field: Field::Citation(_), text, .. } = i {
                        pairs.retain(|(a, b)| text.len() >= a.len() + b.len() && text.starts_with(a) && text.ends_with(b));
                    }
                }
            });
        }
        let (a, b) = pairs.first().copied().unwrap_or(("", ""));
        Around::Text(a, b)
    }
    /// The part of a citation that goes as the short name; `None` if it has a number.
    fn inside<'a>(&self, text: &'a str) -> Option<&'a str> {
        match self {
            Around::Numbered => None,
            Around::Text(a, b) => Some(text.strip_prefix(a).and_then(|t| t.strip_suffix(b)).unwrap_or(text)).filter(|t| !t.trim().is_empty()),
        }
    }
    /// `text:bibliography-configuration`, if the document cites something.
    pub fn configuration(&self, d: &Doc) -> String {
        let hidden = format!("<style:style style:name=\"{HIDDEN}\" style:family=\"text\"><style:text-properties text:display=\"none\"/></style:style>");
        match self {
            Around::Numbered => format!("<text:bibliography-configuration text:prefix=\"[\" text:suffix=\"]\" text:numbered-entries=\"true\" text:sort-by-position=\"true\"/>{hidden}"),
            Around::Text(a, b) if !d.sources.is_empty() => format!("<text:bibliography-configuration text:prefix=\"{a}\" text:suffix=\"{b}\"/>{hidden}"),
            _ => String::new(),
        }
    }
}

// ---------- Numbers of the notes ----------

/// The run that shows the number of a note in it, with its signs around.
pub fn docx_note_mark(d: &Doc, endnote: bool, own: Option<&str>) -> String {
    let t = |s: &str| if s.is_empty() { String::new() } else { format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(s)) };
    let [a, b] = &d.note_numbers[usize::from(endnote)].signs;
    if let Some(m) = own {
        return format!("<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr>{}</w:r><w:r><w:t xml:space=\"preserve\"> </w:t></w:r>", t(m));
    }
    format!("<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr>{}<w:{}Ref/>{}</w:r><w:r><w:t xml:space=\"preserve\"> </w:t></w:r>", t(a), if endnote { "endnote" } else { "footnote" }, t(b))
}
/// The run of a note with its number, and where in it that is.
fn note_mark(n: &mut E) -> Option<(&mut E, usize)> {
    let is_mark = |h: &H| matches!(h, H::E(x) if x.is("w:footnoteRef") || x.is("w:endnoteRef"));
    for p in &mut n.h {
        let H::E(p) = p else { continue };
        for r in &mut p.h {
            let H::E(r) = r else { continue };
            if let Some(at) = r.h.iter().position(is_mark) {
                return Some((r, at));
            }
        }
    }
    None
}
/// Whether a note has something out of the run of its number.
fn has_more(e: &E) -> bool {
    let is_mark = |h: &H| matches!(h, H::E(x) if x.is("w:footnoteRef") || x.is("w:endnoteRef"));
    ["w:drawing", "w:pict", "w:object", "m:oMath", "w:tbl"].iter().any(|n| e.is(n)) || e.is("w:t") && !e.text().trim().is_empty() || !(e.is("w:r") && e.h.iter().any(is_mark)) && e.h.iter().any(|h| matches!(h, H::E(x) if has_more(x)))
}
fn texts(h: &[H]) -> Vec<String> {
    h.iter().filter_map(|h| if let H::E(x) = h { x.is("w:t").then(|| x.text()) } else { None }).collect()
}
/// The signs of some notes, which ODF says once for all of them.
pub fn docx_note_signs<'a>(notes: impl Iterator<Item = &'a mut E>) -> [String; 2] {
    ooxml::note_signs::common(notes.filter_map(|n| {
        let more = has_more(n);
        note_mark(n).map(|(r, at)| ([texts(&r.h[..at]).concat(), texts(&r.h[at..]).concat()], more))
    }))
}
/// Takes them from a note. What is not one of them is text and stays.
pub fn take_note_signs(n: &mut E, signs: &[String; 2]) {
    let Some((r, at)) = note_mark(n) else { return };
    let (before, after) = r.h.split_at_mut(at);
    for (h, sign, is_after) in [(before, &signs[0], false), (after, &signs[1], true)] {
        let new = ooxml::note_signs::without(&texts(h), sign, is_after);
        let old = h.iter_mut().filter_map(|h| if let H::E(x) = h { Some(x) } else { None }).filter(|x| x.is("w:t"));
        for (x, t) in old.zip(new) {
            x.h = vec![H::T(t)];
        }
    }
}
/// The line above the footnotes in DOCX: its separator, or a border in its place.
pub fn docx_separator(d: &Doc) -> String {
    let gap = d.note_gap.map(|g| format!("<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{}\" w:lineRule=\"exact\"/>", (g * 20.).round() as i64)).unwrap_or_default();
    let (mut border, mut ind, mut run) = (String::new(), String::new(), "");
    match d.note_line {
        None => run = "<w:r><w:separator/></w:r>",
        Some(l) if l.thickness > 0. => {
            let text = d.sections.first().map_or(451., |s| s.page.width - s.page.margin[1] - s.page.margin[3]).max(1.);
            let (a, b) = l.sides();
            border = format!("<w:pBdr><w:top w:val=\"single\" w:sz=\"{}\" w:space=\"1\" w:color=\"{:06X}\"/></w:pBdr>", ((l.thickness * 8.).round() as u32).max(2), l.color & 0xFFFFFF);
            ind = format!("<w:ind w:left=\"{}\" w:right=\"{}\"/>", (a * text * 20.).round() as i64, (b * text * 20.).round() as i64);
        }
        _ => {}
    }
    let pp = if border.is_empty() && gap.is_empty() { String::new() } else { format!("<w:pPr>{border}{gap}{ind}</w:pPr>") };
    format!("<w:p>{pp}{run}</w:p>")
}
fn color_of(s: Option<&str>) -> u32 {
    s.and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok()).unwrap_or(0) & 0xFFFFFF
}
/// The same, read.
pub fn docx_note_line(separator: &E, text: f32) -> Option<NoteLine> {
    let p = separator.child("w:p")?;
    if ["w:separator", "w:t", "w:drawing"].iter().any(|k| p.children("w:r").any(|r| r.child(k).is_some())) {
        return None;
    }
    let pp = p.child("w:pPr");
    let Some(top) = pp.and_then(|x| x.path(&["w:pBdr", "w:top"])).filter(|b| !matches!(b.attr("w:val"), None | Some("nil" | "none"))) else { return Some(NoteLine::NONE) };
    let n = |x: Option<&E>, k: &str| x.and_then(|x| x.attr(k)).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite());
    let i = pp.and_then(|x| x.child("w:ind"));
    let side = |a: &str, b: &str| n(i, a).or(n(i, b)).unwrap_or(0.) / 20.;
    let color = color_of(top.attr("w:color"));
    Some(NoteLine::between(side("w:left", "w:start"), side("w:right", "w:end"), text, n(Some(top), "w:sz").map_or(0.5, |v| v / 8.), color))
}
/// `style:footnote-sep`, if it is not the line LibreOffice puts by itself.
pub fn odt_note_line(s: &E) -> Option<NoteLine> {
    let length = |k: &str| s.attr(k).and_then(super::model::length);
    let share = s.attr("style:rel-width").and_then(|w| w.trim_end_matches('%').parse::<f32>().ok()).filter(|w| w.is_finite()).map(|w| w / 100.);
    let width = share.unwrap_or(0.25).clamp(0., 1.);
    let thickness = length("style:width").unwrap_or(0.5);
    let color = color_of(s.attr("style:color"));
    let side = match s.attr("style:adjustment") {
        Some("center") => 0,
        Some("right") => 1,
        _ => -1,
    };
    if s.attr("style:line-style") == Some("none") || thickness <= 0. || width <= 0. {
        return Some(NoteLine::NONE);
    }
    if (width - 0.25).abs() < 0.005 && (thickness - 0.5).abs() < 0.06 && color == 0 && side == -1 {
        return None;
    }
    Some(NoteLine { width, thickness: thickness.min(NoteLine::THICKEST), color, side })
}
/// Its attributes besides the distances: thickness, style, place, length and colour.
pub fn odt_note_line_attrs(l: Option<NoteLine>) -> (f32, String) {
    let l = l.unwrap_or(NoteLine { width: 0.25, thickness: 0.5, color: 0, side: -1 });
    let style = if l.thickness > 0. { "solid" } else { "none" };
    let side = ["left", "center", "right"][(l.side.signum() + 1) as usize];
    (l.thickness, format!("style:line-style=\"{style}\" style:adjustment=\"{side}\" style:rel-width=\"{}%\" style:color=\"#{:06X}\"", (l.width * 100.).round(), l.color & 0xFFFFFF))
}

/// `w:footnotePr` and `w:endnotePr` of the settings, and of the first section, which wins.
pub fn docx_note_numbers(s: &E, d: &mut Doc) {
    if d.note_numbers[0].format.is_empty() {
        d.note_numbers = NoteNumbers::usual();
    }
    for (k, n) in ["w:footnotePr", "w:endnotePr"].iter().enumerate() {
        let val = |x: &str| s.path(&[n, x]).and_then(|y| y.attr("w:val"));
        if let Some(f) = val("w:numFmt").filter(|f| super::looks::odf_number(f).is_some_and(|x| !x.is_empty())) {
            d.note_numbers[k].format = f.into();
        }
        if let Some(n) = val("w:numStart").and_then(|v| v.parse::<u32>().ok()) {
            d.note_numbers[k].start = n.clamp(1, 32767);
        }
        match val("w:numRestart") {
            Some("eachSect") => d.note_numbers[k].restart = NoteRestart::Section,
            Some("eachPage") if k == 0 => d.note_numbers[k].restart = NoteRestart::Page,
            _ => {}
        }
        match val("w:pos") {
            Some("beneathText") if k == 0 => d.note_numbers[k].place = NotePlace::Beneath,
            Some("sectEnd" | "docEnd") if k == 0 => d.note_numbers[k].place = NotePlace::End,
            _ => {}
        }
    }
}
pub fn note_numbers_xml(d: &Doc, k: usize) -> String {
    let (n, usual) = (&d.note_numbers[k], &NoteNumbers::usual()[k]);
    let mut o = match n.place {
        NotePlace::Foot => String::new(),
        NotePlace::Beneath => "<w:pos w:val=\"beneathText\"/>".into(),
        NotePlace::End => "<w:pos w:val=\"docEnd\"/>".into(),
    };
    if !n.format.is_empty() && n.format != usual.format {
        o += &format!("<w:numFmt w:val=\"{}\"/>", xml_escape(&n.format));
    }
    if n.start > 1 {
        o += &format!("<w:numStart w:val=\"{}\"/>", n.start);
    }
    match n.restart {
        NoteRestart::Never => {}
        NoteRestart::Section => o += "<w:numRestart w:val=\"eachSect\"/>",
        NoteRestart::Page => o += "<w:numRestart w:val=\"eachPage\"/>",
    }
    o
}
/// Where the notes start again and where they go, as `text:notes-configuration` says it.
pub fn odt_note_rules(n: &NoteNumbers, endnotes: bool) -> String {
    let restart = match n.restart {
        NoteRestart::Never => "document",
        NoteRestart::Section => "chapter",
        NoteRestart::Page => "page",
    };
    let place = match n.place {
        NotePlace::Foot => "page",
        NotePlace::Beneath => "text",
        NotePlace::End => "document",
    };
    match (endnotes, n.restart) {
        (true, NoteRestart::Never) => String::new(),
        (true, _) => format!(" text:start-numbering-at=\"{restart}\""),
        _ => format!(" text:footnotes-position=\"{place}\" text:start-numbering-at=\"{restart}\""),
    }
}
/// `text:notes-configuration`: its first number is one less.
pub fn odt_note_numbers(styles: &E, d: &mut Doc) {
    d.note_numbers = NoteNumbers::usual();
    for c in styles.children("text:notes-configuration") {
        let k = usize::from(c.attr("text:note-class") == Some("endnote"));
        let f = c.attr("style:num-format").filter(|f| !f.is_empty()).map_or("decimal", super::looks::word_number);
        let start = c.attr("text:start-value").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).min(32766) + 1;
        let restart = match c.attr("text:start-numbering-at") {
            // Unsaid, LibreOffice begins again on every page.
            Some("page") | None if k == 0 => NoteRestart::Page,
            Some("chapter") => NoteRestart::Section,
            _ => NoteRestart::Never,
        };
        let place = match c.attr("text:footnotes-position") {
            Some("text") if k == 0 => NotePlace::Beneath,
            Some("document" | "section") if k == 0 => NotePlace::End,
            _ => NotePlace::Foot,
        };
        if restart == NoteRestart::Section {
            d.warn("Las notas que se numeran por capítulo se cuentan por sección.");
        }
        // The space after the number is part of the text in DOCX.
        let sign = |a: &str, after: bool| {
            let s = c.attr(a).unwrap_or("");
            let s = if ooxml::note_signs::is_sign(s) { s.trim() } else { s.trim_end_matches(|c: char| after && c.is_whitespace()) };
            s.to_string()
        };
        let mut signs = [sign("style:num-prefix", false), sign("style:num-suffix", true)];
        for (i, s) in signs.iter_mut().enumerate() {
            if s.trim().is_empty() {
                s.clear();
            } else if !ooxml::note_signs::can_be(s, i == 1) {
                s.clear();
                d.warn("El texto que rodea el número de las notas es demasiado largo o tiene cifras junto a él: no se lee.");
            }
        }
        d.note_numbers[k] = NoteNumbers { format: f.into(), start, restart, place, signs };
    }
}
