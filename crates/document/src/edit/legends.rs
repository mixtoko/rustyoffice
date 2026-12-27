//! Captions (numbered with a `SEQ` field) and the table of figures built from them.
use super::*;

/// The sequence name of a caption label: what Word and LibreOffice accept as an identifier.
pub fn sequence_name(tag: &str) -> String {
    let n: String = tag.trim().chars().take(40).map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    if n.is_empty() { "Ilustracion".into() } else { n }
}

/// What a `SEQ` instruction asks for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sequence {
    pub name: String,
    /// It just counts on: no switches that set, repeat or hide the number.
    pub plain: bool,
    /// How the number is written, by Word's name.
    pub format: &'static str,
    /// It starts again at each heading of this level, from 1, or a higher one.
    pub restart: Option<u8>,
}
/// The formats of a number in a field: Word's switch and its name in lists.
const FORMATS: [(&str, &str); 5] = [("ARABIC", "decimal"), ("alphabetic", "lowerLetter"), ("ALPHABETIC", "upperLetter"), ("roman", "lowerRoman"), ("ROMAN", "upperRoman")];

pub(super) fn parse_sequence(instr: &str) -> Option<Sequence> {
    let mut w = ooxml::word_fields::words(instr).into_iter();
    if !w.next()?.eq_ignore_ascii_case("SEQ") {
        return None;
    }
    let mut s = Sequence { name: w.next()?, plain: true, format: "decimal", restart: None };
    let mut last = String::new();
    for x in w {
        if last == "\\*" {
            // Only the case of the first letter counts, as in Word.
            let upper = x.starts_with(char::is_uppercase);
            match FORMATS.iter().find(|f| f.0.eq_ignore_ascii_case(&x) && (f.1 == "decimal" || f.0.starts_with(char::is_uppercase) == upper)) {
                Some(f) => s.format = f.1,
                None => s.plain &= x.eq_ignore_ascii_case("MERGEFORMAT"),
            }
        } else if last == "\\s" {
            s.restart = x.parse().ok().filter(|n| (1..=9).contains(n));
            s.plain &= s.restart.is_some();
        } else {
            s.plain &= x == "\\*" || x == "\\s";
        }
        last = x;
    }
    Some(s)
}
/// The heading level whose number a `STYLEREF 1 \s` shows.
fn chapter_level(instr: &str) -> Option<u8> {
    let w = ooxml::word_fields::words(instr);
    let is = w.first()?.eq_ignore_ascii_case("STYLEREF") && w.iter().skip(2).any(|x| x.eq_ignore_ascii_case("\\s"));
    is.then(|| crate::fields::heading_level(w.get(1)?)).flatten()
}

/// How a caption is written.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionLook {
    /// `decimal`, `lowerLetter`, `upperLetter`, `lowerRoman` or `upperRoman`.
    pub format: &'static str,
    /// With the number of the heading 1 it is under, and this between the two.
    pub chapter: Option<char>,
    /// Between the number and the text.
    pub separator: String,
    pub above: bool,
}
impl Default for CaptionLook {
    fn default() -> CaptionLook {
        CaptionLook { format: "decimal", chapter: None, separator: ": ".into(), above: false }
    }
}
/// Whether a field instruction is `SEQ name`.
pub(super) fn is_sequence(instr: &str, name: &str) -> bool {
    parse_sequence(instr).is_some_and(|x| x.name == name)
}
/// The sequence that numbers a paragraph and the number it shows, if it is a caption.
pub(super) fn sequence_of(x: &Elem) -> Option<(String, String)> {
    fields(x).iter().find_map(|c| {
        let n = parse_sequence(&super::references::instruction(x, c))?.name;
        let mut t = String::new();
        super::references::field_text(x, c, &mut t);
        Some((n, t))
    })
}

/// The paragraphs with a sequence in some pieces of the document, in order.
pub(super) fn captions_in(v: &[Child]) -> Vec<u32> {
    // Nearly always there is none, and that is seen without going into each paragraph.
    fn any(x: &Elem) -> bool {
        let seq = |s: &str| s.as_bytes().windows(3).any(|w| w.eq_ignore_ascii_case(b"SEQ"));
        match x.local() {
            "t" | "rPr" | "pPr" => false,
            "instrText" => seq(&x.text()),
            "fldSimple" if x.attr("instr").is_some_and(|i| seq(&i)) => true,
            _ => x.elems().any(any),
        }
    }
    let mut all = vec![];
    for x in v {
        let Child::E(x) = x else { continue };
        if !any(x) {
            continue;
        }
        x.walk(&mut |x| {
            if x.is("p") && fields(x).iter().any(|c| parse_sequence(&super::references::instruction(x, c)).is_some()) {
                all.push(x.id);
            }
        });
    }
    all
}

impl Editor {
    /// Adds a caption paragraph («Ilustración 3: texto») below the paragraph at the cursor,
    /// or below the table it is in, and renumbers the captions after it.
    pub fn insert_caption(&mut self, sel: Selection, tag: &str, text: &str) -> R<Selection> {
        self.insert_caption_with(sel, None, tag, text, &CaptionLook::default())
    }
    /// The same above that paragraph or table, staying on the page where it starts.
    pub fn insert_caption_above(&mut self, sel: Selection, tag: &str, text: &str) -> R<Selection> {
        self.insert_caption_with(sel, None, tag, text, &CaptionLook { above: true, ..Default::default() })
    }
    /// The one of a picture or a chart, beside the paragraph `p` it is in, also in a cell.
    pub fn insert_object_caption(&mut self, sel: Selection, p: u32, tag: &str, text: &str, above: bool) -> R<Selection> {
        self.insert_caption_with(sel, Some(p), tag, text, &CaptionLook { above, ..Default::default() })
    }
    /// The labels of the captions of the document, and how the last one of each is written.
    pub fn caption_labels(&self) -> Vec<(String, CaptionLook)> {
        let mut v: Vec<(String, String, CaptionLook)> = vec![];
        let mut shown = None;
        for x in self.body_elems() {
            let cs = fields(x);
            let is: Vec<String> = cs.iter().map(|c| super::references::instruction(x, c)).collect();
            let Some((k, q)) = is.iter().enumerate().find_map(|(k, i)| Some((k, parse_sequence(i)?))) else { continue };
            // All at once: one by one, each is looked for from the start of the document.
            let Some(p) = shown.get_or_insert_with(|| self.shown()).get(&x.id) else { continue };
            let l = p.logical();
            let Some((from, until)) = super::references::result_span(&p.fonts, &cs[k]) else { continue };
            let cut = |a: u32, b: u32| l.get(a as usize..b as usize).unwrap_or("");
            // Before the number, the label and maybe that of the chapter.
            let chapter = k.checked_sub(1).filter(|j| chapter_level(&is[*j]).is_some()).and_then(|j| super::references::result_span(&p.fonts, &cs[j]));
            let label = cut(0, chapter.map_or(from, |c| c.0)).trim().to_string();
            if label.is_empty() || label.chars().count() > 40 || sequence_name(&label) != q.name {
                continue;
            }
            let rest = cut(until, l.len() as u32);
            let separator: String = rest.chars().take_while(|c| !c.is_alphanumeric()).take(5).collect();
            let look = CaptionLook {
                format: q.format,
                chapter: chapter.and_then(|c| cut(c.1, from).chars().next()),
                separator: if separator.trim().is_empty() || separator.len() == rest.len() { ": ".into() } else { separator },
                above: false,
            };
            match v.iter().position(|y| y.0 == q.name) {
                Some(i) => v[i].2 = look,
                None if v.len() < 100 => v.push((q.name, label, look)),
                None => {}
            }
        }
        v.into_iter().map(|x| (x.1, x.2)).collect()
    }
    /// Whether some heading 1 has a number, for the captions to carry it.
    pub fn has_numbered_chapters(&self) -> bool {
        self.shown().values().any(|q| q.prop.outline == Some(0) && super::references::chapter_number(q).is_some())
    }
    /// Beside the paragraph `object` of a picture, or else beside the cursor's one or its table.
    pub fn insert_caption_with(&mut self, sel: Selection, object: Option<u32>, tag: &str, text: &str, look: &CaptionLook) -> R<Selection> {
        let (p, object, above) = (object.unwrap_or(sel.1.p), object.is_some(), look.above);
        let switch = FORMATS.iter().find(|f| f.1 == look.format).map_or("ARABIC", |f| f.0);
        let separator: String = look.separator.chars().filter(|c| !c.is_control()).take(10).collect();
        if look.chapter.is_some() && !self.has_numbered_chapters() {
            return Err("los títulos de nivel 1 no están numerados".into());
        }
        let tag: String = tag.chars().filter(|c| !c.is_control()).take(40).collect();
        let text: String = text.chars().filter(|c| !c.is_control()).take(1000).collect();
        let name = sequence_name(&tag);
        if !self.order.contains_key(&p) {
            return Err("el cursor no está en el documento".into());
        }
        // Beside the outermost table holding the cursor, else beside its paragraph.
        let r = self.root(p);
        let c = r.path(p).ok_or("el cursor no está en el documento")?;
        let (parent, i) = match (1..c.len()).find(|n| !object && r.at_path(&c[..*n]).is_some_and(|x| x.is("tbl"))) {
            Some(n) => (r.at_path(&c[..n - 1]).ok_or("tabla sin padre")?.id, c[n - 1]),
            None => {
                let (pp, i, _) = self.place(p)?;
                (pp, i)
            }
        };
        let style = self.styles().into_iter().find(|e| e.0 == "+caption" || e.1 == "Leyenda").map(|e| e.0);
        let (at, _) = self.step(sel, false, |e| {
            let id = match &style {
                Some(k) => Some(e.style_id(k)?),
                None => None,
            };
            let style = id.map_or(String::new(), |id| format!("<w:pStyle w:val=\"{}\"/>", ooxml::tree::escape(&id)));
            let ppr = format!("<w:pPr>{style}{}</w:pPr>", if above { "<w:keepNext/>" } else { "" });
            let rest = if text.trim().is_empty() { String::new() } else { format!("{separator}{}", text.trim()) };
            // The numbers are put right below, once it is in its place.
            let (chapter, restart) = match look.chapter {
                Some(c) => (format!("<w:fldSimple w:instr=\" STYLEREF 1 \\s \"><w:r><w:t>1</w:t></w:r></w:fldSimple><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", ooxml::tree::escape(&c.to_string())), " \\s 1"),
                None => (String::new(), ""),
            };
            let x = e.xml(&format!(
                "<w:p>{ppr}<w:r><w:t xml:space=\"preserve\">{} </w:t></w:r>{chapter}<w:fldSimple w:instr=\" SEQ {name} \\* {switch}{restart} \"><w:r><w:t>1</w:t></w:r></w:fldSimple><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                ooxml::tree::escape(&tag),
                ooxml::tree::escape(&rest)
            ));
            // A picture stays with the caption below it.
            let mut x = x;
            let tracks = e.doc.track_changes;
            if tracks {
                e.mark_block(&mut x, true);
            }
            if !above && !e.in_table(p) {
                let (pp, k, mut y) = e.place(p)?;
                // The section ends after the caption, and not between the two.
                if let Some(s) = y.child("pPr").and_then(|q| q.child("sectPr")).cloned() {
                    y.child_mut("pPr").map(|q| q.remove("sectPr"));
                    if let Some(q) = x.child_mut("pPr") {
                        insert(q, s, PPR_ORDER);
                    }
                    // Its end of paragraph is then that of the text, and the new one that of the text.
                    // But if it is as new as the section, it goes with it.
                    let new = resolve::mark_change(&y).is_some_and(|m| m.is("ins") && e.is_own(m));
                    if tracks && !new {
                        x.child_mut("pPr").map(|q| changes::drop_marks(q));
                        e.mark_paragraph(&mut y, "ins");
                    }
                    e.set_paragraph(pp, k, y.clone());
                    e.pending.all = true;
                }
                let mut drawn = false;
                y.walk(&mut |z| drawn |= matches!(z.local(), "drawing" | "pict" | "object"));
                if drawn {
                    let mut pr = y.child("pPr").cloned().unwrap_or_else(|| e.e("pPr", &[]));
                    let was = pr.clone();
                    pr.remove("keepNext");
                    let keep = e.e("keepNext", &[]);
                    insert(&mut pr, keep, PPR_ORDER);
                    if tracks && !e.is_new(&y) {
                        e.note_format(&mut pr, was);
                    }
                    y.remove("pPr");
                    y.children.insert(0, Child::E(pr));
                    e.set_paragraph(pp, k, y);
                }
            }
            let new = x.id;
            e.subst(parent, i + !above as usize, 0, vec![Child::E(x)]);
            let all = e.captions(Some(new));
            e.renumber_captions(&all, &mut 0)?;
            let s = TextPos { p: new, i: 0 };
            Ok((s, s))
        })?;
        // What is typed next goes after it, not before its label.
        let end = TextPos { i: self.len(at.p), ..at };
        Ok((end, end))
    }
    /// The paragraphs of the body with a sequence, in order, and one that has just been put.
    fn captions(&self, new: Option<u32>) -> Vec<u32> {
        let mut all = vec![];
        self.tree.root.walk(&mut |x| {
            if x.is("p") && (Some(x.id) == new || self.groups.get(&x.id) == Some(&0)) && fields(x).iter().any(|c| parse_sequence(&super::references::instruction(x, c)).is_some()) {
                all.push(x.id);
            }
        });
        all
    }
    /// Accepts or rejects changes. If a caption comes or goes with them, the others are numbered
    /// again, as when it was put.
    pub(super) fn keeping_captions(&mut self, change: impl FnOnce(&mut Self) -> R<()>) -> R<()> {
        let (before, names) = (self.captions(None), self.moved_names());
        change(self)?;
        if names.is_some() {
            self.drop_moved(names);
        }
        if before.is_empty() {
            return Ok(());
        }
        let after = self.captions(None);
        if after.is_empty() || after == before { Ok(()) } else { self.renumber_captions(&after, &mut 0) }
    }
    /// A caption has come, gone or moved: the others are numbered again, and what refers to them says it.
    pub(super) fn follow_captions(&mut self) -> R<()> {
        let all = self.captions(None);
        self.renumber_captions(&all, &mut 0)?;
        self.follow_references(&all.into_iter().collect())
    }
    /// Puts the numbers of these paragraphs with sequences, in order, up to date.
    pub(super) fn renumber_captions(&mut self, sequences: &[u32], changed: &mut usize) -> R<()> {
        // The number of the headings before each one, only if some of them asks for it.
        let mut asks = false;
        for p in sequences {
            let (_, _, x) = self.place(*p)?;
            asks |= fields(&x).iter().any(|c| {
                let i = super::references::instruction(&x, c);
                chapter_level(&i).is_some() || parse_sequence(&i).is_some_and(|s| s.restart.is_some())
            });
        }
        let mut chapters: HashMap<u32, [(u32, String); 9]> = HashMap::new();
        if asks {
            let (shown, wanted): (_, HashSet<u32>) = (self.shown(), sequences.iter().copied().collect());
            let mut now: [(u32, String); 9] = Default::default();
            let mut n = 0;
            self.tree.root.walk(&mut |x| {
                if !x.is("p") {
                    return;
                }
                if let (Some(l), Some(p)) = (shown.get(&x.id).and_then(|p| p.prop.outline).filter(|l| *l < 9), shown.get(&x.id)) {
                    n += 1;
                    for (i, c) in now.iter_mut().enumerate().skip(l as usize) {
                        // Those below start again under each new one above.
                        *c = (n, if i == l as usize { super::references::chapter_number(p).unwrap_or_default() } else { String::new() });
                    }
                }
                if wanted.contains(&x.id) {
                    chapters.insert(x.id, now.clone());
                }
            });
        }
        // The count of each one and the heading it is of.
        let mut count: HashMap<String, (usize, u32)> = HashMap::new();
        for p in sequences {
            let here = chapters.remove(p).unwrap_or_default();
            self.refresh_fields(*p, changed, &mut |_, i| {
                if let Some(l) = chapter_level(i) {
                    // Word shows a 0 where there is none.
                    return Some(Some(&here[l as usize - 1].1).filter(|t| !t.is_empty()).map_or("0", |t| t).to_string());
                }
                let s = parse_sequence(i)?;
                let (k, of) = count.entry(s.name).or_default();
                let heading = s.restart.map_or(*of, |l| here[l as usize - 1].0);
                if heading != *of {
                    (*k, *of) = (0, heading);
                }
                if s.plain {
                    *k += 1;
                    return Some(crate::numbering::number(*k as i64, s.format));
                }
                // A hidden one counts too, and `\r` sets the count; any other switch is left alone.
                let w = ooxml::word_fields::words(i);
                match w.iter().position(|x| x.starts_with("\\r")) {
                    Some(j) => *k = w[j][2..].parse().ok().or_else(|| w.get(j + 1)?.parse().ok()).unwrap_or(*k),
                    None if w.iter().any(|x| x == "\\h") => *k += 1,
                    None => {}
                }
                None
            })?;
        }
        Ok(())
    }
}
