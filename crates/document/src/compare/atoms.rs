//! A paragraph as a list of words and objects, and back to runs.
use super::resolve::{deletes, is_wrapper, mark_deleted};
use super::side::{is_wide, Hash, Look, Side};
use super::{Engine, NONE};
use ooxml::tree::{Child, Elem};

pub(super) enum What {
    /// Word, space or sign, with the run each part comes from.
    Text(Vec<(u32, String)>),
    /// Something else inside a run.
    InRun(u32, Elem),
    /// Children of the paragraph that go together: a link, a field, an equation.
    Whole(Vec<Elem>),
    /// Bookmark or limit of a comment: it is not compared.
    Loose(Elem),
    /// End of a paragraph, with the paragraph without text.
    Mark(Elem),
}
pub(super) struct Atom {
    pub key: u64,
    pub what: What,
    pub rev: u32,
}
impl Atom {
    pub fn is_loose(&self) -> bool {
        matches!(self.what, What::Loose(_))
    }
    /// Text without letters or digits.
    pub fn is_separator(&self) -> bool {
        matches!(&self.what, What::Text(v) if v.iter().all(|x| !x.1.contains(char::is_alphanumeric)))
    }
    pub fn note_reference(&self) -> Option<&Elem> {
        match &self.what {
            What::InRun(_, e) if matches!(e.local(), "footnoteReference" | "endnoteReference") => Some(e),
            _ => None,
        }
    }
}

struct Flat<'x> {
    side: &'x Side,
    part: usize,
    look: Look,
    out: Vec<Atom>,
    /// The last atom is a word or a space that can go on in the next run.
    open: u8,
    /// Field that has not ended yet.
    field: Vec<Elem>,
    depth: i32,
}

/// The change that has everything a link holds.
fn sole_change(e: &Elem) -> Option<&Elem> {
    let e = if e.is("sdt") { e.child("sdtContent")? } else { e };
    let first = e.elems().find(|x| is_wrapper(x))?;
    e.elems().all(|x| is_wrapper(x) && deletes(x) == deletes(first) || x.local().starts_with("bookmark") || x.is("proofErr")).then_some(first)
}

impl Engine<'_> {
    /// Words and objects of a paragraph whose fields end in it.
    pub(super) fn flatten(&mut self, side: &Side, p: &Elem, part: usize, look: Look) -> Vec<Atom> {
        let mut f = Flat { side, part, look, out: vec![], open: 0, field: vec![], depth: 0 };
        self.flatten_in(p, NONE, &mut f);
        // Only if the field was cut by a change: nothing is lost, it just goes whole.
        if !f.field.is_empty() {
            let v = std::mem::take(&mut f.field);
            f.whole(v, NONE);
        }
        f.out
    }
    fn flatten_in(&mut self, p: &Elem, rev: u32, f: &mut Flat) {
        for x in p.elems() {
            match x.local() {
                n if n.ends_with("Pr") => {}
                "proofErr" | "moveFromRangeStart" | "moveFromRangeEnd" | "moveToRangeStart" | "moveToRangeEnd" => {}
                _ if is_wrapper(x) => {
                    let mut v = self.revs[rev as usize].clone();
                    v.push(self.wrapper_of(x));
                    self.revs.push(v);
                    let k = self.revs.len() as u32 - 1;
                    self.flatten_in(x, k, f);
                }
                "r" => {
                    let has = x.child("fldChar").is_some();
                    if has || f.depth > 0 {
                        f.depth += super::field_balance(x).0;
                        f.field.push(x.clone());
                        if f.depth <= 0 {
                            f.depth = 0;
                            let v = std::mem::take(&mut f.field);
                            f.whole(v, rev);
                        }
                        continue;
                    }
                    self.flatten_run(x, rev, f);
                }
                _ if f.depth > 0 => f.field.push(x.clone()),
                "hyperlink" | "fldSimple" | "sdt" | "smartTag" if sole_change(x).is_some() => {
                    // A new link is written as a link with everything inside inserted.
                    let mut y = x.clone();
                    let mut v = self.revs[rev as usize].clone();
                    v.extend(sole_change(x).map(|w| self.wrapper_of(w)));
                    self.revs.push(v);
                    let inside = if y.is("sdt") { y.child_mut("sdtContent") } else { Some(&mut y) };
                    if let Some(c) = inside {
                        c.children = std::mem::take(&mut c.children)
                            .into_iter()
                            .flat_map(|h| match h {
                                Child::E(w) if is_wrapper(&w) => w.children,
                                h => vec![h],
                            })
                            .collect();
                    }
                    f.whole(vec![y], self.revs.len() as u32 - 1);
                }
                "hyperlink" | "fldSimple" | "sdt" | "smartTag" | "customXml" | "dir" | "bdo" | "oMath" | "oMathPara" => f.whole(vec![x.clone()], rev),
                _ => f.out.push(Atom { key: 0, what: What::Loose(x.clone()), rev: NONE }),
            }
        }
    }
    fn flatten_run(&mut self, r: &Elem, rev: u32, f: &mut Flat) {
        let mut shell = r.childless();
        shell.children.extend(r.child("rPr").cloned().map(Child::E));
        self.runs.push(shell);
        let k = self.runs.len() as u32 - 1;
        for x in r.elems() {
            match x.local() {
                "t" | "delText" => f.text(&x.text(), k, rev),
                "rPr" | "lastRenderedPageBreak" => {}
                "commentReference" => {
                    let mut s = self.runs[k as usize].clone();
                    s.children.push(Child::E(x.clone()));
                    f.out.push(Atom { key: 0, what: What::Loose(s), rev: NONE });
                }
                n => {
                    let mut h = Hash::new();
                    match n {
                        // The text of the note is compared apart.
                        "footnoteReference" | "endnoteReference" => h.tag(n),
                        "tab" | "ptab" | "br" | "cr" | "noBreakHyphen" | "softHyphen" | "sym" | "drawing" | "pict" | "object" | "AlternateContent" | "ruby" => f.side.feed(x, f.part, f.look, &mut h),
                        _ => {
                            h.tag(n);
                            f.side.feed(x, f.part, f.look, &mut h);
                        }
                    }
                    f.open = 0;
                    f.out.push(Atom { key: h.0, what: What::InRun(k, x.clone()), rev });
                }
            }
        }
    }

    // ---------- Back to runs ----------

    /// Children of a paragraph: runs again, with the changes around them.
    pub(super) fn render(&mut self, v: Vec<Atom>) -> Vec<Child> {
        let mut out: Vec<Child> = vec![];
        let mut group: Vec<Child> = vec![];
        let (mut rev, mut run) = (NONE, u32::MAX);
        let mut text = String::new();
        for a in v {
            // Loose marks do not cut a change.
            let new_rev = if a.is_loose() { rev } else { a.rev };
            if new_rev != rev {
                self.end_text(&mut text, &mut group);
                let g = std::mem::take(&mut group);
                out.extend(self.wrap(g, rev));
                (rev, run) = (new_rev, u32::MAX);
            }
            match a.what {
                What::Text(v) => {
                    for (k, s) in v {
                        self.enter_run(k, &mut run, &mut text, &mut group);
                        text.push_str(&s);
                    }
                }
                What::InRun(k, e) => {
                    self.enter_run(k, &mut run, &mut text, &mut group);
                    self.end_text(&mut text, &mut group);
                    if let Some(Child::E(r)) = group.last_mut() {
                        r.children.push(Child::E(e));
                    }
                }
                What::Whole(v) => {
                    self.end_text(&mut text, &mut group);
                    run = u32::MAX;
                    group.extend(v.into_iter().map(Child::E));
                }
                What::Loose(e) | What::Mark(e) => {
                    self.end_text(&mut text, &mut group);
                    run = u32::MAX;
                    group.push(Child::E(e));
                }
            }
        }
        self.end_text(&mut text, &mut group);
        out.extend(self.wrap(group, rev));
        out
    }
    fn enter_run(&mut self, k: u32, run: &mut u32, text: &mut String, group: &mut Vec<Child>) {
        if *run != k {
            self.end_text(text, group);
            let r = self.runs[k as usize].clone();
            let r = self.renumber(r);
            group.push(Child::E(r));
            *run = k;
        }
    }
    fn end_text(&mut self, text: &mut String, group: &mut [Child]) {
        if text.is_empty() {
            return;
        }
        let mut t = self.elem("t");
        if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) || text.contains("  ") {
            t.set_attr("xml:space", "preserve");
        }
        t.set_text(text);
        text.clear();
        if let Some(Child::E(r)) = group.last_mut() {
            r.children.push(Child::E(t));
        }
    }
    /// The same element with new identifiers: a run cut in several is repeated.
    pub(super) fn renumber(&mut self, mut e: Elem) -> Elem {
        e.walk_mut(&mut |x| x.id = self.id());
        e
    }
    /// Puts text inside the wrappers of a change, where the format allows them.
    pub(super) fn wrap(&mut self, v: Vec<Child>, rev: u32) -> Vec<Child> {
        if rev == NONE {
            return v;
        }
        let mut out = vec![];
        let mut group: Vec<Child> = vec![];
        for h in v {
            match h {
                Child::E(e) if matches!(e.local(), "r" | "oMath" | "oMathPara") => group.push(Child::E(e)),
                Child::E(mut e) => {
                    self.close_wrap(&mut group, rev, &mut out);
                    // A link cannot go inside a change: the change goes inside it.
                    let inside = match e.local() {
                        "hyperlink" | "fldSimple" | "smartTag" | "customXml" | "dir" | "bdo" => Some(&mut e),
                        "sdt" => e.child_mut("sdtContent"),
                        _ => None,
                    };
                    if let Some(x) = inside {
                        let v = std::mem::take(&mut x.children);
                        x.children = self.wrap(v, rev);
                    }
                    out.push(Child::E(e));
                }
                h => {
                    self.close_wrap(&mut group, rev, &mut out);
                    out.push(h);
                }
            }
        }
        self.close_wrap(&mut group, rev, &mut out);
        out
    }
    fn close_wrap(&mut self, group: &mut Vec<Child>, rev: u32, out: &mut Vec<Child>) {
        if group.is_empty() {
            return;
        }
        let mut v = std::mem::take(group);
        let around = self.revs[rev as usize].clone();
        if around.iter().any(deletes) {
            v.iter_mut().for_each(|h| if let Child::E(e) = h { mark_deleted(e) });
        }
        for mut w in around.into_iter().rev() {
            w.id = self.id();
            w.children = v;
            v = vec![Child::E(w)];
        }
        out.append(&mut v);
    }
}

impl Flat<'_> {
    fn whole(&mut self, v: Vec<Elem>, rev: u32) {
        let mut h = Hash::new();
        h.tag("whole");
        v.iter().for_each(|x| self.side.feed(x, self.part, self.look, &mut h));
        self.open = 0;
        self.out.push(Atom { key: h.0, what: What::Whole(v), rev });
    }
    fn text(&mut self, s: &str, run: u32, rev: u32) {
        let mut rest = s;
        while let Some(c) = rest.chars().next() {
            let class = |c: char| match c {
                c if c.is_whitespace() => 1,
                c if c.is_alphanumeric() && !is_wide(c.encode_utf8(&mut [0; 4])) => 2,
                _ => 0,
            };
            // A change can be in the middle of a word: letter by letter, both sides are always cut the same.
            let k = if self.look == Look::Plain { class(c) } else { 0 };
            let n = if k == 0 { c.len_utf8() } else { rest.find(|x| class(x) != k).unwrap_or(rest.len()) };
            let (w, next) = rest.split_at(n);
            rest = next;
            match self.out.last_mut() {
                // The same word, in another run.
                Some(Atom { key, what: What::Text(v), rev: r }) if k != 0 && self.open == k && *r == rev => {
                    let mut h = Hash(*key);
                    h.text(w);
                    *key = h.0;
                    v.push((run, w.into()));
                }
                _ => {
                    let mut h = Hash::new();
                    h.text(w);
                    self.out.push(Atom { key: h.0, what: What::Text(vec![(run, w.into())]), rev });
                }
            }
            self.open = k;
        }
    }
}
