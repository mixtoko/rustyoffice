//! Drop caps, automatic hyphenation, line numbering and live fields, written as Word writes them.
use super::*;
use crate::typography::{LineNumbers, LineRestart};

/// What the drop cap dialog sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropCapSettings {
    /// Lines it spans, 2 to 10.
    pub lines: u8,
    /// Letters of the paragraph that go big.
    pub letters: u8,
    /// Gap to the text, in points.
    pub distance: f32,
}

/// Fields offered by Insert > Field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldKind {
    Date,
    Time,
    Page,
    Pages,
    Author,
    Title,
    Subject,
    FileName,
}

/// What comes before `autoHyphenation` in `w:settings`.
pub(super) const BEFORE_HYPHENATION: &[&str] = &[
    "writeProtection", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText",
    "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges",
    "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign",
    "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions", "doNotTrackMoves",
    "doNotTrackFormatting", "documentProtection", "autoFormatOverride", "styleLockTheme", "styleLockQFSet", "defaultTabStop",
];
/// Order of the children of `w:sectPr`.
const SECTPR: &[&str] = &[
    "headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg",
    "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange",
];

fn twips(v: f32) -> String {
    ((v * 20.).round() as i64).to_string()
}

impl Editor {
    /// The frame paragraph of the drop cap of paragraph `p` (`p` itself if it is one).
    pub fn drop_cap_frame(&self, p: u32) -> Option<u32> {
        if self.paragraph(p)?.prop.drop_cap.is_some() {
            return Some(p);
        }
        let prev = self.neighbor(p, -1)?;
        self.paragraph(prev)?.prop.drop_cap?;
        let (a, i, _) = self.place(prev).ok()?;
        let (b, k, _) = self.place(p).ok()?;
        (a == b && i + 1 == k).then_some(prev)
    }
    /// Where to put what is not letters: of a drop cap only those are seen, so after it.
    pub(super) fn out_of_cap(&self, sel: Selection) -> Selection {
        if sel.0 != sel.1 || self.paragraph(sel.1.p).is_none_or(|p| p.prop.drop_cap.is_none()) {
            return sel;
        }
        self.cap_and_rest(sel.1.p, false).map_or(sel, |(_, p)| (TextPos { p, i: 0 }, TextPos { p, i: 0 }))
    }
    /// The two paragraphs that are one for who reads them, the one of the drop cap `p` and the one
    /// it goes with. With `either`, `p` may be the second one.
    pub(super) fn cap_and_rest(&self, p: u32, either: bool) -> Option<(u32, u32)> {
        let cap = if self.paragraph(p)?.prop.drop_cap.is_some() { p } else { self.drop_cap_frame(p).filter(|_| either)? };
        let rest = if cap == p { self.neighbor(p, 1)? } else { p };
        (self.drop_cap_frame(rest) == Some(cap)).then_some((cap, rest))
    }
    /// What to replace in the letters of a drop cap and in the text after them, read together. A
    /// match that takes from both gives the letters as many as they had, and is counted once: how
    /// many are there twice.
    pub(super) fn replacements_past_cap(&self, (cap, rest): (u32, u32), pattern: &search::Pattern, by: &str, only: Option<TextPos>, only_look: bool) -> (Vec<(u32, Vec<(usize, usize, String)>)>, usize) {
        let (head, tail) = (self.logical(cap), self.logical(rest));
        let cut = head.len();
        let (mut a, mut b) = (vec![], vec![]);
        let mut across = false;
        for (d, h, by) in pattern.replacements(&format!("{head}{tail}"), by) {
            if h <= cut && d < cut {
                a.push((d, h, by));
            } else if d >= cut {
                b.push((d - cut, h - cut, by));
            } else {
                across = true;
                let k = by.char_indices().nth(head[d..].chars().count()).map_or(by.len(), |x| x.0);
                a.push((d, cut, by[..k].to_string()));
                b.push((0, h - cut, by[k..].to_string()));
            }
        }
        for (p, t, v) in [(cap, &head, &mut a), (rest, &tail, &mut b)] {
            self.keep_within(p, t, v, false);
            self.keep_format(p, v);
        }
        // Both parts of the one across, or none.
        let whole = across && a.last().is_some_and(|x| x.1 == cut) && b.first().is_some_and(|x| x.0 == 0);
        if across && !whole {
            a.retain(|x| x.1 != cut);
            b.retain(|x| x.0 != 0);
        }
        if let Some(s) = only {
            let before = |x: &(usize, usize, String)| x.0 == s.i as usize;
            if s.p == rest {
                b.retain(|x| before(x) && !(whole && x.0 == 0));
                a.clear();
            } else {
                a.retain(before);
                b.retain(|x| whole && x.0 == 0 && a.last().is_some_and(|x| x.1 == cut));
            }
        }
        let mut twice = whole && !a.is_empty() && !b.is_empty();
        // Left without letters, it takes the next one of the text.
        if let ([(0, h, new)], false) = (&mut a[..], only_look) {
            let from = if whole { b.first().map_or(0, |x| x.1) } else { 0 };
            let gap = tail[from..].len() - tail[from..].trim_start().len();
            let next = tail[from + gap..].chars().next().filter(|c| !matches!(c, '\u{fffc}' | '\u{1}'));
            if let Some(c) = next.filter(|_| *h == cut && new.is_empty()) {
                let end = from + gap + c.len_utf8();
                let free = b.get(whole as usize).is_none_or(|x| x.0 >= end);
                if free {
                    new.push(c);
                    if whole { b[0].1 = end } else { b.insert(0, (0, end, String::new())) }
                    twice = true;
                }
            }
        }
        (vec![(cap, a), (rest, b)], twice as usize)
    }
    /// The drop cap of the paragraph at `p`, as the dialog shows it.
    pub fn drop_cap_at(&self, p: u32) -> Option<DropCapSettings> {
        let f = self.drop_cap_frame(p)?;
        let x = self.paragraph(f)?;
        let d = x.prop.drop_cap?;
        Some(DropCapSettings { lines: d.lines, letters: x.text().chars().count().clamp(1, 255) as u8, distance: d.distance })
    }

    /// Puts a drop cap on the paragraph at the cursor, changes it, or (`None`) takes it away.
    pub fn set_drop_cap(&mut self, sel: Selection, d: Option<DropCapSettings>) -> R<Selection> {
        let p = sel.1.p;
        if !self.in_body(p) || self.in_table(p) {
            return Err("la letra capital va en un párrafo del texto, fuera de tablas".into());
        }
        if self.doc.track_changes {
            return Err("desactiva el control de cambios para poner o quitar la letra capital".into());
        }
        let frame = self.drop_cap_frame(p);
        if frame.is_none() && d.is_none() {
            return Ok(sel);
        }
        // The paragraph the letter belongs to.
        let target = match frame {
            Some(f) if f == p => self.neighbor(p, 1).ok_or("la letra capital no tiene párrafo")?,
            _ => p,
        };
        self.step(sel, false, |e| {
            let mut cursor = sel.1;
            let (parent, mut k, mut x) = e.place(target)?;
            // Out with the old frame: its letters go back to the start of the paragraph.
            if let Some(f) = frame {
                let (beside, _, fx) = e.place(f)?;
                // That of a box anchored in the letter is not the paragraph the letter is of.
                if beside != parent || k == 0 {
                    return Err("la letra capital no tiene párrafo".into());
                }
                let ff = e.fonts(target);
                let rpr = format_at(&x, &ff, 0);
                let mut runs: Vec<Child> = vec![];
                for h in fx.children.iter() {
                    let Child::E(r) = h else { continue };
                    if r.is("pPr") {
                        continue;
                    }
                    let mut r = r.clone();
                    if r.is("r") {
                        r.remove("rPr");
                        if let Some(q) = &rpr {
                            r.children.insert(0, Child::E(e.tree.copy(q)));
                        }
                    }
                    runs.push(Child::E(r));
                }
                let n = e.len(f);
                let at = after_ppr(&x);
                x.children.splice(at..at, runs);
                if cursor.p == target {
                    cursor.i += n;
                } else if cursor.p == f {
                    cursor = TextPos { p: target, i: cursor.i.min(n) };
                }
                k -= 1;
                e.touched.insert(x.id);
                e.subst(parent, k, 2, vec![Child::E(x.clone())]);
                e.reread()?;
            }
            let Some(d) = d else { return Ok((cursor, cursor)) };
            // The first letters of the paragraph go into a new frame paragraph before it.
            let logical = e.logical(target);
            let mut b = 0;
            for (n, (i, c)) in logical.char_indices().enumerate() {
                if n >= d.letters.max(1) as usize || c.is_control() || c == ' ' && n > 0 {
                    break;
                }
                b = i + c.len_utf8();
            }
            if b == 0 {
                return Err("el párrafo no empieza por texto".into());
            }
            let letters = logical[..b].to_string();
            let f = e.fonts(target);
            let (parent, k, mut x) = e.place(target)?;
            let mut rpr = format_at(&x, &f, 0).unwrap_or_else(|| e.e("rPr", &[]));
            let body = e.paragraph(target).and_then(|p| p.chunks.first().map(|t| t.prop.size)).unwrap_or(11.);
            let lines = d.lines.clamp(2, 10);
            // Like Word: a size that spans the lines, on a frame with exact line height.
            let line = body * 1.17;
            let size = ((lines - 1) as f32 * line / 0.7 + body).clamp(4., 800.);
            rpr.remove("sz");
            rpr.remove("szCs");
            rpr.remove("position");
            let hp = ((size * 2.).round() as i64).to_string();
            for n in ["sz", "szCs"] {
                let s = e.e(n, &[("val", &hp)]);
                insert(&mut rpr, s, R_ORDER);
            }
            let run = e.run(&letters, Some(&rpr));
            let pstyle = x.child("pPr").and_then(|q| q.child("pStyle")).cloned();
            // If its style numbers it, the number is of the text: with one here too it would count twice.
            let unnumbered = if pstyle.is_some() { "<w:numPr><w:numId w:val=\"0\"/></w:numPr>" } else { "" };
            let mut frame = e.xml(&format!(
                "<w:p><w:pPr><w:keepNext/><w:framePr w:dropCap=\"drop\" w:lines=\"{lines}\" w:hSpace=\"{}\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/>{unnumbered}<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{}\" w:lineRule=\"exact\"/><w:textAlignment w:val=\"baseline\"/></w:pPr></w:p>",
                twips(d.distance.clamp(0., 200.)),
                twips(lines as f32 * line)
            ));
            if let (Some(s), Some(q)) = (pstyle, frame.child_mut("pPr")) {
                q.children.insert(0, Child::E(s));
            }
            frame.children.push(Child::E(run));
            delete_in(&mut x, &f, 0, b as u32);
            if cursor.p == target {
                cursor.i = cursor.i.saturating_sub(b as u32);
            }
            e.touched.insert(x.id);
            e.subst(parent, k, 1, vec![Child::E(frame), Child::E(x)]);
            Ok((cursor, cursor))
        })
    }

    /// Automatic hyphenation of the whole document (`w:autoHyphenation`).
    pub fn set_hyphenation(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let i = self.settings_part()?;
        self.step(sel, false, |e| {
            let r = &e.others[i].tree.root;
            let id = r.id;
            if let Some(k) = r.children.iter().position(|h| matches!(h, Child::E(x) if x.is("autoHyphenation"))) {
                e.subst(id, k, 1, vec![]);
            }
            if on {
                let r = &e.others[i].tree.root;
                let k = r.children.iter().rposition(|h| matches!(h, Child::E(x) if BEFORE_HYPHENATION.contains(&x.local()))).map_or(0, |k| k + 1);
                let x = e.e("autoHyphenation", &[]);
                e.subst(id, k, 0, vec![Child::E(x)]);
            }
            Ok(sel)
        })
    }

    /// Whether the chosen paragraphs may be hyphenated (`w:suppressAutoHyphens`).
    pub fn set_paragraph_hyphenation(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let v = self.spans(self.normalized(sel));
        if v.is_empty() {
            return Err("pon el cursor en un párrafo".into());
        }
        self.step(sel, false, |e| {
            for p in v {
                let (pp, i, mut x) = e.place(p)?;
                let old = x.child("pPr").cloned();
                if x.child("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.children.insert(0, Child::E(q));
                }
                let s = (!on).then(|| e.e("suppressAutoHyphens", &[]));
                // A style that forbids it needs an explicit "no" to allow it.
                let style = e.paragraph(p).map(|q| q.prop.no_hyphenation).unwrap_or(false);
                let s = s.or_else(|| style.then(|| e.e("suppressAutoHyphens", &[("val", "0")])));
                let Some(q) = x.child_mut("pPr") else { continue };
                q.remove("suppressAutoHyphens");
                if let Some(s) = s {
                    insert(q, s, PPR_ORDER);
                }
                if e.doc.track_changes && !e.is_new(&x) {
                    let old = old.unwrap_or_else(|| e.e("pPr", &[]));
                    if let Some(q) = x.child_mut("pPr") {
                        e.note_format(q, old);
                    }
                }
                e.set_paragraph(pp, i, x);
            }
            Ok(sel)
        })
    }

    /// Line numbers in the section of the cursor; `None` takes them away.
    pub fn set_line_numbers(&mut self, sel: Selection, l: Option<LineNumbers>) -> R<Selection> {
        self.in_section(sel, |e, s| {
            s.remove("lnNumType");
            let Some(l) = l else { return Ok(()) };
            let restart = match l.restart {
                LineRestart::Page => "newPage",
                LineRestart::Section => "newSection",
                LineRestart::Continuous => "continuous",
            };
            let count = l.count_by.clamp(1, 100).to_string();
            let start = l.start.clamp(1, 100_000).saturating_sub(1).to_string();
            let mut x = e.e("lnNumType", &[("countBy", &count), ("restart", restart)]);
            if l.start > 1 {
                let p = e.pre.clone();
                x.set_attr(&format!("{p}:start"), &start);
            }
            if l.distance > 0. {
                let p = e.pre.clone();
                x.set_attr(&format!("{p}:distance"), &twips(l.distance.min(200.)));
            }
            insert(s, x, SECTPR);
            Ok(())
        })
    }

    /// Whether the paragraphs chosen get line numbers (`w:suppressLineNumbers`).
    pub fn set_paragraph_line_numbers(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let v = self.spans(self.normalized(sel));
        self.step(sel, false, |e| {
            for p in v {
                let (pp, i, mut x) = e.place(p)?;
                let old = x.child("pPr").cloned();
                if x.child("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.children.insert(0, Child::E(q));
                }
                let s = (!on).then(|| e.e("suppressLineNumbers", &[]));
                let Some(q) = x.child_mut("pPr") else { continue };
                q.remove("suppressLineNumbers");
                if let Some(s) = s {
                    insert(q, s, PPR_ORDER);
                }
                if e.doc.track_changes && !e.is_new(&x) {
                    let old = old.unwrap_or_else(|| e.e("pPr", &[]));
                    if let Some(q) = x.child_mut("pPr") {
                        e.note_format(q, old);
                    }
                }
                e.set_paragraph(pp, i, x);
            }
            Ok(sel)
        })
    }

    /// A field at the cursor, with its value of now as the saved result.
    pub fn insert_field_of_kind(&mut self, sel: Selection, k: FieldKind, page: usize, pages: usize) -> R<Selection> {
        let lang = self.language_here(sel.1);
        let picture = |time| format!("{} \\@ \"{}\"", if time { "TIME" } else { "DATE" }, crate::fields::default_picture(&lang, time));
        let own;
        let instr = match k {
            FieldKind::Page => return self.insert_field(sel, NewField::Page, page, pages),
            FieldKind::Pages => return self.insert_field(sel, NewField::Pages, page, pages),
            FieldKind::Date | FieldKind::Time => {
                own = picture(k == FieldKind::Time);
                &own
            }
            FieldKind::Author => "AUTHOR",
            FieldKind::Title => "TITLE",
            FieldKind::Subject => "SUBJECT",
            FieldKind::FileName => "FILENAME",
        };
        let kind = crate::fields::parse(instr).ok_or("campo desconocido")?;
        let field = crate::fields::Field { kind, cached: String::new(), case: None };
        let res = field.value(&self.doc.field_data, &lang);
        let res = if res.is_empty() { " ".to_string() } else { res };
        self.insert_field_xml(sel, &format!(" {instr} "), &res)
    }

    /// The word at a place, with where it starts and ends, for the thesaurus.
    pub fn word_at(&self, s: TextPos) -> Option<(Selection, String)> {
        let t = self.logical(s.p);
        let i = (s.i as usize).min(t.len());
        let es = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-');
        let a = t[..i].char_indices().rev().take_while(|(_, c)| es(*c)).last().map_or(i, |x| x.0);
        let b = t[i..].char_indices().find(|(_, c)| !es(*c)).map_or(t.len(), |x| i + x.0);
        let w = t[a..b].trim_matches(['\'', '’', '-']).to_string();
        if w.is_empty() || !w.chars().any(char::is_alphabetic) {
            return None;
        }
        let a = a + t[a..b].find(w.as_str()).unwrap_or(0);
        Some(((TextPos { p: s.p, i: a as u32 }, TextPos { p: s.p, i: (a + w.len()) as u32 }), w))
    }
}
