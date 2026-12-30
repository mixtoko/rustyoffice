//! Lists to choose: bullets and numbering by level, and the numbering of the headings.
use super::*;

/// One level of a list.
#[derive(Clone, Debug)]
pub struct ListLevel {
    /// As Word names it: `bullet`, `decimal`, `lowerLetter`, `upperRoman`, `none`…
    pub format: String,
    /// The bullet, or the number with what goes around it: `%1.%2)`.
    pub text: String,
    pub start: u32,
    /// Where the text starts and how far to the left of it the number does, in points.
    pub left: f32,
    pub hanging: f32,
    pub look: MarkLook,
}
/// How the number or the bullet looks, when it is not like the text, and what goes after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkLook {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub color: Option<u32>,
    pub font: Option<String>,
    /// From where it starts: to the right of there (0), centred on it (1) or to its left (2).
    pub align: u8,
    /// A tab (0), a space (1) or nothing (2).
    pub follow: u8,
}
const ALIGNS: [&str; 3] = ["left", "center", "right"];
const FOLLOWS: [&str; 3] = ["tab", "space", "nothing"];
impl PartialEq for ListLevel {
    /// The measures, as they are stored.
    fn eq(&self, o: &ListLevel) -> bool {
        self.format == o.format && self.text == o.text && self.start == o.start && tw(self.left) == tw(o.left) && tw(self.hanging) == tw(o.hanging) && self.look == o.look
    }
}
/// The nine levels of a list.
pub type ListLevels = Vec<ListLevel>;

/// Levels that repeat these formats and texts; `%` stands for the number of the level.
fn repeated(v: &[(&str, &str)]) -> ListLevels {
    (0..9)
        .map(|i| {
            let (f, t) = v[i % v.len()];
            ListLevel { format: f.into(), text: if f == "bullet" { t.into() } else { t.replace('%', &format!("%{}", i + 1)) }, start: 1, left: 36. * (i + 1) as f32, hanging: 18., look: MarkLook::default() }
        })
        .collect()
}
/// Each level shows those above: 1, 1.1, 1.1.1.
fn legal(end: &str, first: &str) -> ListLevels {
    (0..9)
        .map(|i| {
            let n: Vec<String> = (1..=i + 1).map(|k| format!("%{k}")).collect();
            let hanging = 18. + 9. * i as f32;
            ListLevel { format: "decimal".into(), text: if i == 0 && !first.is_empty() { first.into() } else { n.join(".") + end }, start: 1, left: 18. * i as f32 + hanging, hanging, look: MarkLook::default() }
        })
        .collect()
}
/// Bulleted lists to choose from.
pub fn bullet_library() -> Vec<ListLevels> {
    [["•", "◦", "▪"], ["◦", "▪", "•"], ["▪", "◦", "•"], ["–", "–", "–"], ["➢", "–", "•"], ["✓", "–", "•"], ["◆", "◦", "▪"], ["→", "–", "•"]].iter().map(|b| repeated(&b.map(|c| ("bullet", c)))).collect()
}
/// Numbered lists to choose from.
pub fn number_library() -> Vec<ListLevels> {
    let (n, a, i, aa, ii) = ("decimal", "lowerLetter", "lowerRoman", "upperLetter", "upperRoman");
    vec![
        repeated(&[(n, "%."), (a, "%."), (i, "%.")]),
        repeated(&[(n, "%)"), (a, "%)"), (i, "%)")]),
        repeated(&[(n, "(%)"), (a, "(%)"), (i, "(%)")]),
        legal(".", ""),
        legal("", ""),
        repeated(&[(a, "%)"), (n, "%)"), (i, "%)")]),
        repeated(&[(aa, "%."), (n, "%."), (a, "%.")]),
        repeated(&[(ii, "%."), (aa, "%."), (n, "%.")]),
    ]
}
/// Ways of numbering the headings. `chapter` is that word in the language of the document.
pub fn chapter_library(chapter: &str) -> Vec<ListLevels> {
    let flush = |mut v: ListLevels| {
        for (i, l) in v.iter_mut().enumerate() {
            l.hanging = 21.6 + 7.2 * i as f32;
            l.left = l.hanging;
        }
        v
    };
    let mut named = flush(legal("", &format!("{chapter} %1")));
    // The word needs more room than a number.
    (named[0].left, named[0].hanging) = (0., 0.);
    vec![flush(legal("", "")), flush(legal(".", "")), named, flush(repeated(&[("upperRoman", "%."), ("upperLetter", "%."), ("decimal", "%."), ("lowerLetter", "%)")]))]
}

const LVL_ORDER: &[&str] = &["start", "numFmt", "AlternateContent", "lvlRestart", "pStyle", "isLgl", "suff", "lvlText", "lvlPicBulletId", "legacy", "lvlJc", "pPr", "rPr"];
const NUMBERING_ORDER: &[&str] = &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"];

fn val(e: &Elem, n: &str) -> Option<String> {
    e.child(n).and_then(|x| x.attr("val"))
}
fn abstract_of<'a>(a: &'a Tree, num: i64) -> Option<(&'a Elem, &'a Elem)> {
    let is = |x: &Elem, n: &str, id: &str| x.is(n) && x.attr(if n == "num" { "numId" } else { "abstractNumId" }).as_deref() == Some(id);
    let n = a.root.elems().find(|x| is(x, "num", &num.to_string()))?;
    let id = val(n, "abstractNumId")?;
    Some((a.root.elems().find(|x| is(x, "abstractNum", &id))?, n))
}
/// The element of a level, as the list has it or as its definition does.
fn level_of(abs: &Elem, num: Option<&Elem>, i: usize) -> Option<Elem> {
    let is = |x: &&Elem| x.attr("ilvl").and_then(|v| v.parse().ok()) == Some(i);
    let own = num.and_then(|n| n.elems().filter(|x| x.is("lvlOverride")).find(is)).and_then(|o| o.child("lvl"));
    own.or_else(|| abs.elems().filter(|x| x.is("lvl")).find(is)).cloned()
}
fn read_level(l: &Elem, i: usize) -> ListLevel {
    let twips = |n: &[&str]| l.child("pPr").and_then(|p| p.child("ind")).and_then(|d| n.iter().find_map(|n| d.attr(n))).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.) / 20.;
    let other = l.child("AlternateContent");
    let zeros = other.and_then(|x| x.child("Choice")?.child("numFmt")).or(l.child("numFmt")).and_then(|x| x.attr("format")).filter(|f| ooxml::word_fields::zeros(f).is_some());
    let format = zeros.or_else(|| val(l, "numFmt")).or_else(|| val(other?.child("Fallback")?, "numFmt")).unwrap_or_else(|| "decimal".into());
    let text = val(l, "lvlText").unwrap_or_default();
    let symbols = format == "bullet" && text.chars().any(|c| (0xF000..=0xF0FF).contains(&(c as u32)));
    let text = if format == "bullet" { text.chars().map(symbol).collect() } else { text };
    let r = l.child("rPr");
    let on = |n: &str| r.and_then(|r| r.child(n)).map(|x| !matches!(x.attr("val").as_deref(), Some("0" | "false" | "off")));
    let look = MarkLook {
        // Not those of symbols, which the bullet has already been read with.
        font: r.and_then(|r| r.child("rFonts")).and_then(|f| f.attr("ascii").or_else(|| f.attr("hAnsi"))).filter(|f| !symbols && !f.trim().is_empty()),
        bold: on("b"),
        italic: on("i"),
        color: r.and_then(|r| val(r, "color")).and_then(|c| u32::from_str_radix(&c, 16).ok()).filter(|c| *c <= 0xFFFFFF),
        align: match val(l, "lvlJc").as_deref() {
            Some("center") => 1,
            Some("right" | "end") => 2,
            _ => 0,
        },
        follow: val(l, "suff").and_then(|s| FOLLOWS.iter().position(|f| *f == s)).unwrap_or(0) as u8,
    };
    ListLevel { format, text, start: val(l, "start").and_then(|v| v.parse().ok()).unwrap_or(if i == 0 { 1 } else { 0 }), left: twips(&["left", "start"]), hanging: twips(&["hanging"]) - twips(&["firstLine"]), look }
}
fn read_levels(abs: &Elem, num: Option<&Elem>) -> ListLevels {
    (0..9)
        .map(|i| level_of(abs, num, i).map_or(ListLevel { format: "none".into(), text: String::new(), start: 1, left: 36. * (i + 1) as f32, hanging: 18., look: MarkLook::default() }, |l| read_level(&l, i)))
        .collect()
}
fn tw(p: f32) -> String {
    ((p * 20.).round() as i32).to_string()
}

/// The style of the paragraphs of the lists, and that of plain text.
/// Whether a paragraph is only the big letters another one begins with.
pub(super) fn is_drop_cap(x: &Elem) -> bool {
    x.is("p") && x.child("pPr").and_then(|p| p.child("framePr")).and_then(|f| f.attr("dropCap")).is_some_and(|d| d != "none")
}

pub(super) struct ListStyle {
    id: String,
    normal: String,
}
impl ListStyle {
    /// Gives it to a paragraph of plain text, or takes it away. A style that was chosen stays.
    pub fn put(&self, e: &mut Editor, q: &mut Elem, on: bool) {
        let now = q.child("pStyle").and_then(|s| s.attr("val")).unwrap_or_default();
        if on && (now.is_empty() || now == self.normal) {
            q.remove("pStyle");
            let k = e.e("pStyle", &[("val", &self.id)]);
            insert(q, k, PPR_ORDER);
        } else if !on && now == self.id {
            q.remove("pStyle");
        }
    }
}

impl Editor {
    fn numbering_tree(&mut self) -> R<(String, Tree)> {
        let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W}\"/>");
        self.read_part("numbering", "numbering", &is_blank)
    }
    /// Levels of the list a paragraph is in, and which one is its.
    pub fn list_levels(&mut self, p: u32) -> Option<(ListLevels, usize)> {
        let (num, level) = self.paragraph(p)?.prop.num.filter(|n| n.0 > 0)?;
        // Without creating the part just to look.
        self.part_of("numbering")?;
        let (_, a) = self.numbering_tree().ok()?;
        let (abs, n) = abstract_of(&a, num)?;
        Some((read_levels(abs, Some(n)), level.min(8)))
    }
    /// Writes a definition with these levels, on top of what there was in another one, and a
    /// list that uses it. Returns the number of the list.
    fn define_list(&mut self, a: &mut Tree, levels: &[ListLevel], over: Option<i64>, headings: &[(usize, String)], restart: bool) -> i64 {
        let former: Vec<Option<Elem>> = match over.and_then(|n| abstract_of(a, n)) {
            Some((abs, n)) => (0..9).map(|i| level_of(abs, Some(n), i)).collect(),
            None => vec![None; 9],
        };
        // The same definition, if it is already there: a list more, not a definition more.
        let same = a.root.elems().filter(|x| x.is("abstractNum") && x.child("numStyleLink").is_none()).find(|x| {
            let linked = |i: usize| level_of(x, None, i).and_then(|l| val(&l, "pStyle"));
            read_levels(x, None) == levels && (0..9).all(|i| linked(i) == headings.iter().find(|h| h.0 == i).map(|h| h.1.clone()))
        });
        let free = |a: &Tree, tag: &str, id: &str, first: i64| ooxml::parts::free_number(a.root.elems().filter(|x| x.is(tag)).filter_map(|x| x.attr(id)?.parse().ok()), first, i32::MAX as i64);
        let pre = a.root.prefix().to_string();
        let abs = match same.and_then(|x| x.attr("abstractNumId")) {
            Some(id) => id,
            None => {
                let id = free(a, "abstractNum", "abstractNumId", 0);
                let mut x = a.from_text(&format!("<{pre}:abstractNum xmlns:{pre}=\"{W}\" {pre}:abstractNumId=\"{id}\"><{pre}:multiLevelType {pre}:val=\"multilevel\"/></{pre}:abstractNum>"));
                for (i, l) in levels.iter().enumerate().take(9) {
                    let before = former[i].as_ref();
                    let mut e = match before {
                        Some(b) => a.copy(b),
                        None => a.new(&format!("{pre}:lvl")),
                    };
                    let changed = |f: &dyn Fn(&ListLevel) -> bool| before.is_none_or(|b| f(&read_level(b, i)));
                    let custom = ooxml::word_fields::zeros(&l.format).map(|_| {
                        a.from_text(&format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:{pre}=\"{W}\"><mc:Choice Requires=\"w14\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><{pre}:numFmt {pre}:val=\"custom\" {pre}:format=\"{}\"/></mc:Choice><mc:Fallback><{pre}:numFmt {pre}:val=\"decimal\"/></mc:Fallback></mc:AlternateContent>", l.format))
                    });
                    let mut set = |e: &mut Elem, n: &str, v: &str| {
                        e.remove(n);
                        let mut k = a.new(&format!("{pre}:{n}"));
                        k.set_attr(&format!("{pre}:val"), v);
                        insert(e, k, LVL_ORDER);
                    };
                    e.set_attr(&format!("{pre}:ilvl"), &i.to_string());
                    set(&mut e, "start", &l.start.to_string());
                    if changed(&|b| b.format != l.format || b.text != l.text) {
                        e.remove("AlternateContent");
                        match custom {
                            Some(f) => {
                                e.remove("numFmt");
                                insert(&mut e, f, LVL_ORDER);
                            }
                            None => set(&mut e, "numFmt", &l.format),
                        }
                        set(&mut e, "lvlText", &l.text);
                        // The font of the old bullet would draw something else.
                        if let Some(r) = e.child_mut("rPr").filter(|_| before.is_none_or(|b| read_level(b, i).look.font.is_none())) {
                            r.remove("rFonts");
                        }
                        e.remove("lvlPicBulletId");
                    }
                    if e.child("lvlJc").is_none() {
                        set(&mut e, "lvlJc", "left");
                    }
                    let was = before.map(|b| read_level(b, i).look).unwrap_or_default();
                    if was.align != l.look.align {
                        set(&mut e, "lvlJc", ALIGNS[l.look.align.min(2) as usize]);
                    }
                    if was.follow != l.look.follow {
                        set(&mut e, "suff", FOLLOWS[l.look.follow.min(2) as usize]);
                    }
                    e.remove("pStyle");
                    if let Some(h) = headings.iter().find(|h| h.0 == i) {
                        set(&mut e, "pStyle", &h.1);
                    }
                    if changed(&|b| b.left != l.left || b.hanging != l.hanging) {
                        if e.child("pPr").is_none() {
                            let k = a.new(&format!("{pre}:pPr"));
                            insert(&mut e, k, LVL_ORDER);
                        }
                        let mut d = a.new(&format!("{pre}:ind"));
                        d.set_attr(&format!("{pre}:left"), &tw(l.left));
                        d.set_attr(&format!("{pre}:{}", if l.hanging < 0. { "firstLine" } else { "hanging" }), &tw(l.hanging.abs()));
                        if let Some(p) = e.child_mut("pPr") {
                            p.remove("ind");
                            // The stop of the number went with the old indent.
                            p.remove("tabs");
                            insert(p, d, PPR_ORDER);
                        }
                    }
                    if (was.bold, was.italic, was.color, &was.font) != (l.look.bold, l.look.italic, l.look.color, &l.look.font) {
                        let mut r = match e.child("rPr") {
                            Some(r) => r.clone(),
                            None => a.new(&format!("{pre}:rPr")),
                        };
                        e.remove("rPr");
                        let flag = |v: Option<bool>| v.map(|v| if v { "1" } else { "0" }.to_string());
                        for (n, more, was, now) in [
                            ("b", "bCs", flag(was.bold), flag(l.look.bold)),
                            ("i", "iCs", flag(was.italic), flag(l.look.italic)),
                            ("color", "", was.color.map(|c| c.to_string()), l.look.color.map(|c| c.to_string())),
                        ] {
                            if was == now {
                                continue;
                            }
                            r.remove(n);
                            r.remove(more);
                            if let Some(v) = now {
                                let mut k = a.new(&format!("{pre}:{n}"));
                                if n == "color" { theme_edit::painted(&mut k, "val", l.look.color) } else { k.set_attr(&format!("{pre}:val"), &v) }
                                insert(&mut r, k, R_ORDER);
                            }
                        }
                        if was.font != l.look.font {
                            r.remove("rFonts");
                            if let Some(name) = &l.look.font {
                                let mut k = a.new(&format!("{pre}:rFonts"));
                                for n in ["ascii", "hAnsi", "cs"] {
                                    k.set_attr(&format!("{pre}:{n}"), name);
                                }
                                insert(&mut r, k, R_ORDER);
                            }
                        }
                        if !r.children.is_empty() {
                            insert(&mut e, r, LVL_ORDER);
                        }
                    }
                    x.children.push(Child::E(e));
                }
                insert(&mut a.root, x, NUMBERING_ORDER);
                id.to_string()
            }
        };
        let n = free(a, "num", "numId", 1);
        let start = levels.first().map_or(1, |l| l.start);
        let starts = if restart { format!("<{pre}:lvlOverride {pre}:ilvl=\"0\"><{pre}:startOverride {pre}:val=\"{start}\"/></{pre}:lvlOverride>") } else { String::new() };
        let x = a.from_text(&format!("<{pre}:num xmlns:{pre}=\"{W}\" {pre}:numId=\"{n}\"><{pre}:abstractNumId {pre}:val=\"{abs}\"/>{starts}</{pre}:num>"));
        insert(&mut a.root, x, NUMBERING_ORDER);
        n
    }
    /// The style that plain text takes in a list, as in Word: with no space between its paragraphs.
    /// To put one it is made if there is none, except where the list goes on from one without it.
    pub(super) fn list_style(&mut self, first: Option<u32>, put: bool) -> R<Option<ListStyle>> {
        const NAME: &str = "List Paragraph";
        let i = self.styles_part()?;
        let r = &self.others[i].tree.root;
        let mut normal = String::new();
        let mut id = None;
        for s in r.elems().filter(|s| s.is("style") && s.attr("type").as_deref() == Some("paragraph")) {
            if s.attr("default").is_some_and(|d| d == "1" || d == "true") {
                normal = s.attr("styleId").unwrap_or_default();
            }
            if val(s, "name").is_some_and(|n| n.eq_ignore_ascii_case(NAME)) {
                id = s.attr("styleId");
            }
        }
        let plain = |s: &str| s.is_empty() || s == normal;
        if put && first.and_then(|p| self.neighbor(p, -1)).and_then(|p| self.paragraph(p)).is_some_and(|p| p.prop.num.is_some_and(|n| n.0 > 0) && plain(&p.prop.style)) {
            return Ok(None);
        }
        let id = match id {
            Some(id) => id,
            None if !put => return Ok(None),
            None => {
                let mut id = "ListParagraph".to_string();
                while r.elems().any(|s| s.attr("styleId").is_some_and(|x| x.eq_ignore_ascii_case(&id))) {
                    id.push('x');
                }
                let base = if normal.is_empty() { String::new() } else { format!("<w:basedOn w:val=\"{}\"/>", ooxml::tree::escape(&normal)) };
                self.insert_style(&format!("<w:style xmlns:w=\"{W}\" w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{NAME}\"/>{base}<w:qFormat/><w:pPr><w:contextualSpacing/></w:pPr></w:style>"))?;
                id
            }
        };
        Ok(Some(ListStyle { id, normal }))
    }
    /// Puts the selected paragraphs in a list with these levels. With just the cursor in a
    /// list, it is the whole list that changes.
    pub fn set_list(&mut self, sel: Selection, levels: &[ListLevel]) -> R<Selection> {
        let mut v = self.spans(self.normalized(sel));
        let first = *v.first().ok_or("el cursor no está en un texto que se pueda editar")?;
        levels.iter().for_each(|l| self.theme_for(l.look.color));
        // Only what says its list itself: that of a heading comes from its style.
        let own = |e: &Self, p: u32| {
            let direct = e.root(p).find(p)?.child("pPr")?.child("numPr").is_some();
            e.paragraph(p)?.prop.num.map(|n| n.0).filter(|n| *n > 0 && direct)
        };
        let now = own(self, first);
        if sel.0 == sel.1 {
            if let Some(n) = now {
                v = self.ids.iter().copied().filter(|p| own(self, *p) == Some(n)).collect();
            }
        }
        let caps = self.drop_covered(&mut v);
        let (part, mut a) = self.numbering_tree()?;
        let numbered = levels.first().is_some_and(|l| l.format != "bullet");
        // The list just above goes on, if it is the same.
        let above = v.first().and_then(|p| self.neighbor(*p, -1)).and_then(|p| own(self, p)).filter(|n| abstract_of(&a, *n).is_some_and(|(x, n)| read_levels(x, Some(n)) == levels));
        let num = match above {
            Some(n) => n,
            None => self.define_list(&mut a, levels, now, &[], numbered),
        };
        self.q.set(&part, a.write());
        let style = self.list_style(v.first().copied(), true)?;
        self.step(sel, false, |e| {
            for p in v {
                let level = e.paragraph(p).and_then(|x| x.prop.num).filter(|n| n.0 > 0).map_or(0, |n| n.1);
                e.put_in_list(p, num, level as usize, &style)?;
            }
            e.dress_caps(caps, &style)?;
            e.pending.all = true;
            Ok(sel)
        })
    }

    /// Takes away the paragraphs of the cells another one covers, those of the drop caps, those of WordArt and those that are
    /// there only to end a section of an ODF document, which are as low as they can be: nobody sees their
    /// number, but in a list they would be counted. Returns the drop caps: they go with the paragraph they begin,
    /// also in its style.
    pub(super) fn drop_covered(&self, v: &mut Vec<u32>) -> Vec<u32> {
        let Some(first) = v.first() else { return vec![] };
        let mut caps = HashSet::new();
        let mut covered = HashSet::new();
        self.root(*first).walk(&mut |x| {
            if is_drop_cap(x) {
                caps.insert(x.id);
                covered.insert(x.id);
            }
            if x.is("p") && x.attr("end").is_some() && x.child("r").is_none() {
                covered.insert(x.id);
            }
            let art = |x: &Elem| x.is("wsp") && x.child("bodyPr").and_then(|b| b.child("prstTxWarp")).and_then(|w| w.attr("prst")).is_some_and(|p| p != "textNoShape");
            if x.is("tc") && table_layout::vmerge(x) == Some(false) || art(x) {
                x.walk(&mut |p| if p.is("p") { covered.insert(p.id); });
            }
        });
        if v.iter().all(|p| covered.contains(p)) {
            return vec![];
        }
        let caps = v.iter().copied().filter(|p| caps.contains(p)).collect();
        v.retain(|p| !covered.contains(p));
        caps
    }
    /// Gives the drop caps of the paragraphs of a list the style of those: with another, the space between them changes.
    pub(super) fn dress_caps(&mut self, caps: Vec<u32>, style: &Option<ListStyle>) -> R<()> {
        for p in caps {
            let (pp, i, mut x) = self.place(p)?;
            if let Some((s, q)) = style.as_ref().zip(x.child_mut("pPr")) {
                s.put(self, q, true);
                self.set_paragraph(pp, i, x);
            }
        }
        Ok(())
    }
    fn put_in_list(&mut self, p: u32, num: i64, level: usize, style: &Option<ListStyle>) -> R<()> {
        let (pp, i, mut x) = self.place(p)?;
        if x.child("pPr").is_none() {
            let q = self.e("pPr", &[]);
            x.children.insert(0, Child::E(q));
        }
        let mut k = self.e("numPr", &[]);
        let l = self.e("ilvl", &[("val", &level.to_string())]);
        let m = self.e("numId", &[("val", &num.to_string())]);
        k.children = vec![Child::E(l), Child::E(m)];
        if let Some(q) = x.child_mut("pPr") {
            q.remove("numPr");
            q.remove("ind");
            if let Some(s) = style {
                s.put(self, q, true);
            }
            insert(q, k, PPR_ORDER);
            self.set_paragraph(pp, i, x);
        }
        Ok(())
    }
    /// The list, and its level, whose next number is what has been typed at the start of a
    /// paragraph: "4)" when the last item of one above is "3)".
    pub fn list_that_goes_on(&mut self, p: u32, typed: &str) -> Option<(i64, usize)> {
        // Only what can be a number of a list: the whole document is not gone through for nothing.
        if typed.chars().count() > 8 || !typed.ends_with(['.', ')']) || !typed.contains(char::is_alphanumeric) {
            return None;
        }
        let k = *self.order.get(&p)?;
        let mut seen: Vec<(i64, i64)> = vec![];
        let mut last: Vec<(i64, i64, String)> = vec![];
        for q in self.ids[..k].iter().rev() {
            let Some(x) = self.paragraph(*q) else { continue };
            let Some((num, level)) = x.prop.num.filter(|n| n.0 > 0).map(|n| (n.0, n.1 as i64)) else { continue };
            // The last item of each level of each list.
            if seen.contains(&(num, level)) {
                continue;
            }
            // Those further up are not what is being gone on with.
            if seen.len() == 32 {
                break;
            }
            seen.push((num, level));
            if let Some(m) = &x.mark {
                last.push((num, level, m.text.trim().to_string()));
            }
        }
        if last.is_empty() {
            return None;
        }
        let (_, a) = self.numbering_tree().ok()?;
        last.into_iter().find_map(|(num, level, mark)| {
            let (x, n) = abstract_of(&a, num)?;
            let l = read_levels(x, Some(n)).into_iter().nth(level as usize)?;
            let own = format!("%{}", level + 1);
            // With the number of another level ("2.1") it would have to be known where that one goes.
            if l.format == "bullet" || l.text.matches('%').count() != 1 || !l.text.contains(&own) {
                return None;
            }
            let shown = |n: i64| l.text.replace(&own, &crate::number(n, &l.format)).trim() == typed;
            let n = (1..=999).find(|n| shown(*n))?;
            (l.text.replace(&own, &crate::number(n - 1, &l.format)).trim() == mark).then_some((num, level as usize))
        })
    }
    /// Whether a paragraph is an item of a list that is not of headings, and of bullets or of numbers.
    fn item(&mut self, p: u32) -> Option<(i64, usize, bool)> {
        let x = self.paragraph(p).filter(|x| x.prop.outline.is_none())?;
        let (num, level) = x.prop.num.filter(|n| n.0 > 0)?;
        let (levels, l) = self.list_levels(p)?;
        let f = &levels.get(l)?.format;
        (f != "none").then_some((num, level, f == "bullet"))
    }
    /// Another document, as `insert_document`; if it goes beside a list and what touches it are items of the same
    /// kind, they are more items of that list.
    pub fn insert_document_in_list(&mut self, sel: Selection, p: crate::compare::Patch) -> R<Selection> {
        let before: HashSet<u32> = self.ids.iter().copied().collect();
        self.as_one(|e| {
            let s = e.insert_document(sel, p)?;
            let new: Vec<u32> = e.ids.iter().copied().filter(|i| !before.contains(i)).collect();
            e.lists_of_their_own(s, &new)?;
            e.join_beside(s, &new)
        })
    }
    /// The numbered lists of some new paragraphs that are, for being equal, one of those there were: they would
    /// go on with its numbers from wherever they are.
    fn lists_of_their_own(&mut self, sel: Selection, new: &[u32]) -> R<()> {
        let num = |e: &Self, p: &u32| e.paragraph(*p).and_then(|x| x.prop.num).map_or(0, |n| n.0);
        let mut there: HashSet<i64> = self.ids.iter().filter(|p| !new.contains(p)).map(|p| num(self, p)).collect();
        there.remove(&0);
        for p in new {
            let n = num(self, p);
            if !there.contains(&n) || self.item(*p).is_none_or(|x| x.2) {
                continue;
            }
            let (part, mut a) = self.numbering_tree()?;
            let Some((abs, _)) = abstract_of(&a, n) else { continue };
            let (id, start) = (abs.attr("abstractNumId").unwrap_or_default(), read_levels(abs, None).first().map_or(1, |l| l.start));
            let own = ooxml::parts::free_number(a.root.elems().filter(|x| x.is("num")).filter_map(|x| x.attr("numId")?.parse().ok()), 1, i32::MAX as i64);
            let x = a.from_text(&format!("<w:num xmlns:w=\"{W}\" w:numId=\"{own}\"><w:abstractNumId w:val=\"{id}\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>"));
            insert(&mut a.root, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
            let its: Vec<u32> = new.iter().copied().filter(|q| num(self, q) == n).collect();
            self.pending.all = true;
            self.step(sel, false, |e| {
                e.q.set(&part, a.write());
                for q in its {
                    let (pp, i, mut x) = e.place(q)?;
                    if let Some(k) = x.child_mut("pPr").and_then(|q| q.child_mut("numPr")).and_then(|k| k.child_mut("numId")) {
                        k.set_attr(&format!("{}:val", e.pre), &own.to_string());
                    }
                    e.set_paragraph(pp, i, x);
                }
                Ok(sel)
            })?;
        }
        Ok(())
    }
    /// Those of some new items in a row that touch a list of their kind go on with it, and look as its paragraph
    /// beside them.
    pub fn join_beside(&mut self, sel: Selection, v: &[u32]) -> R<Selection> {
        let (Some(first), Some(last)) = (v.first(), v.last()) else { return Ok(sel) };
        for (end, d) in [(*first, -1), (*last, 1)] {
            let Some(like) = self.neighbor(end, d) else { continue };
            let (Some((num, base, bullets)), Ok((parent, _, x))) = (self.item(like), self.place(like)) else { continue };
            let Some((levels, _)) = self.list_levels(like) else { continue };
            let q = x.child("pPr").cloned();
            let mut all: Vec<u32> = v.to_vec();
            if d > 0 {
                all.reverse();
            }
            let mut own = vec![];
            for p in all {
                let Some((n, level, b)) = self.item(p) else { break };
                if n == num || self.place(p)?.0 != parent || level == 0 && b != bullets {
                    break;
                }
                // One of below goes too, if the list has what is wanted of it there.
                if levels.get(base + level).is_some_and(|l| l.format != "none" && (l.format == "bullet") == b) {
                    own.push((p, level));
                }
            }
            if own.is_empty() {
                continue;
            }
            return self.step(sel, false, |e| {
                for (p, level) in own {
                    e.look_as_item(p, q.as_ref(), num, base, level)?;
                }
                Ok(sel)
            });
        }
        Ok(sel)
    }
    /// The properties of an item of a list for another paragraph, `below` levels under it. Its mark, its section
    /// and where the pages begin are its own.
    fn look_as_item(&mut self, p: u32, like: Option<&Elem>, num: i64, base: usize, below: usize) -> R<()> {
        let (pp, i, mut x) = self.place(p)?;
        let old = x.child("pPr").cloned().unwrap_or_else(|| self.e("pPr", &[]));
        let mut q = match like {
            Some(q) => self.tree.copy(q),
            None => self.e("pPr", &[]),
        };
        for n in ["rPr", "sectPr", "pPrChange", "pageBreakBefore", "framePr"] {
            q.remove(n);
        }
        if below > 0 {
            q.remove("ind");
            q.remove("numPr");
            let mut k = self.e("numPr", &[]);
            let l = self.e("ilvl", &[("val", &(base + below).to_string())]);
            let m = self.e("numId", &[("val", &num.to_string())]);
            k.children = vec![Child::E(l), Child::E(m)];
            insert(&mut q, k, PPR_ORDER);
        }
        for n in ["rPr", "sectPr", "pPrChange"] {
            if let Some(y) = old.child(n) {
                insert(&mut q, y.clone(), PPR_ORDER);
            }
        }
        if self.doc.track_changes && !self.is_new(&x) {
            self.note_format(&mut q, old);
        }
        x.remove("pPr");
        x.children.insert(0, Child::E(q));
        self.set_paragraph(pp, i, x);
        Ok(())
    }
    /// The paragraph becomes one more item of a list that there is above.
    pub fn go_on_with_list(&mut self, sel: Selection, (num, level): (i64, usize)) -> R<Selection> {
        let p = sel.1.p;
        let style = self.list_style(Some(p), true)?;
        self.step(sel, false, |e| {
            e.put_in_list(p, num, level, &style)?;
            e.pending.all = true;
            Ok(sel)
        })
    }

    // ---------- Headings ----------

    /// Heading styles of the document: level from 0, place among the styles and identifier.
    fn headings(&mut self) -> R<Vec<(usize, String)>> {
        let i = self.styles_part()?;
        let mut v: Vec<(usize, String)> = self.others[i]
            .tree
            .root
            .elems()
            .filter(|s| s.is("style") && s.attr("type").as_deref() == Some("paragraph"))
            .filter_map(|s| {
                let n = val(s, "name")?.to_lowercase().strip_prefix("heading ")?.parse::<usize>().ok()?;
                Some(((1..=9).contains(&n).then_some(n - 1)?, s.attr("styleId")?))
            })
            .collect();
        v.light_sort();
        v.dedup_by_key(|x| x.0);
        Ok(v)
    }
    /// List the first heading takes its number from.
    fn chapter_list(&mut self) -> Option<i64> {
        self.part_of("numbering")?;
        let h = self.headings().ok()?;
        let i = self.styles_part().ok()?;
        let r = &self.others[i].tree.root;
        h.iter().find_map(|(_, id)| r.elems().find(|s| s.attr("styleId").as_ref() == Some(id))?.child("pPr")?.child("numPr")?.child("numId")?.attr("val")?.parse::<i64>().ok().filter(|n| *n > 0))
    }
    /// How the headings are numbered, if they are.
    pub fn chapters(&mut self) -> Option<ListLevels> {
        let n = self.chapter_list()?;
        let (_, a) = self.numbering_tree().ok()?;
        let (abs, num) = abstract_of(&a, n)?;
        Some(read_levels(abs, Some(num)))
    }
    /// Numbers the headings of the whole document by their level, or stops doing it.
    pub fn set_chapters(&mut self, sel: Selection, levels: Option<&[ListLevel]>) -> R<Selection> {
        let former = self.chapter_list();
        if levels.is_none() && former.is_none() {
            return Ok(sel);
        }
        self.step(sel, false, |e| {
            if levels.is_some() {
                // The first three are always there; the others get their number when created.
                for n in 1..=3 {
                    if !e.headings()?.iter().any(|h| h.0 + 1 == n) {
                        e.style_id(&format!("+heading {n}"))?;
                    }
                }
            }
            let headings = e.headings()?;
            let num = match levels {
                Some(l) => {
                    let (part, mut a) = e.numbering_tree()?;
                    let n = e.define_list(&mut a, l, former, &headings, false);
                    e.q.set(&part, a.write());
                    Some(n)
                }
                None => None,
            };
            for (level, id) in headings {
                e.number_style(&id, num.map(|n| (n, level)))?;
            }
            e.pending.all = true;
            Ok(sel)
        })
    }
    /// Gives a paragraph style its place in a list. It has to be within a step.
    fn number_style(&mut self, id: &str, num: Option<(i64, usize)>) -> R<()> {
        let i = self.styles_part()?;
        let r = &self.others[i].tree.root;
        let (root, pre) = (r.id, r.prefix().to_string());
        let k = r.children.iter().position(|h| matches!(h, Child::E(e) if e.is("style") && e.attr("styleId").as_deref() == Some(id))).ok_or("no existe ese estilo")?;
        let Child::E(s) = &r.children[k] else { return Ok(()) };
        let mut s = s.clone();
        if s.child("pPr").is_none() {
            if num.is_none() {
                return Ok(());
            }
            let q = self.tree.new(&format!("{pre}:pPr"));
            insert(&mut s, q, doc_styles::STYLE_ORDER);
        }
        let Some(q) = s.child_mut("pPr") else { return Ok(()) };
        let had = q.remove("numPr");
        if let Some((n, l)) = num {
            // Its indent would hide that of the list.
            q.remove("ind");
            let x = self.tree.from_text(&format!("<{pre}:numPr xmlns:{pre}=\"{W}\"><{pre}:ilvl {pre}:val=\"{l}\"/><{pre}:numId {pre}:val=\"{n}\"/></{pre}:numPr>"));
            insert(q, x, PPR_ORDER);
        } else if !had {
            return Ok(());
        }
        self.subst(root, k, 1, vec![Child::E(s)]);
        Ok(())
    }
    /// A heading style just created follows the numbering of the others.
    pub(super) fn number_new_heading(&mut self, name: &str, id: &str) -> R<()> {
        let Some(l) = name.strip_prefix("heading ").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=9).contains(n)) else { return Ok(()) };
        match self.chapter_list() {
            Some(n) => self.number_style(id, Some((n, l - 1))),
            None => Ok(()),
        }
    }
}
