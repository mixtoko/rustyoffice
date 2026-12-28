//! Several edits one after another, chosen at random with a fixed seed, in two copies of a document:
//! one with tracking and the other without. After each one, accepting all is the other copy and
//! rejecting all is the document of before; undoing all of it is too, and redoing it leaves the same.
use super::tracked_wide_tests::*;
use super::*;

pub(super) struct Dice(pub u64);
impl Dice {
    pub fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n.max(1)
    }
}
/// The first paragraph of what is edited: the body or, `inside`, the only other text there is.
fn home(e: &Editor, inside: bool) -> u32 {
    let body = e.start().p;
    e.ids.iter().copied().find(|p| !inside || !e.same_story(body, *p)).unwrap_or(body)
}
/// The places, each with what is seen before it: the same ones are the same place in both copies.
pub(super) fn keyed(e: &Editor, inside: bool) -> Vec<(String, TextPos)> {
    let first = home(e, inside);
    let mut o = String::new();
    let mut v = vec![];
    for p in e.ids.iter().filter(|p| e.same_story(first, **p)) {
        let t = e.logical(*p);
        let gone: Vec<bool> = runs(&e.fonts(*p)).flat_map(|(_, x)| vec![x.deleted; x.len as usize]).collect();
        for (i, c) in t.char_indices() {
            v.push((o.clone(), TextPos { p: *p, i: i as u32 }));
            if !gone.get(i).copied().unwrap_or(false) {
                o.push(c);
            }
        }
        v.push((o.clone(), TextPos { p: *p, i: t.len() as u32 }));
        let x = e.root(*p).find(*p).unwrap();
        // Before a table there is nothing it could be joined to.
        let alone = || e.place(*p).is_ok_and(|(pp, i, _)| {
            let next = e.root(pp).find(pp).and_then(|c| c.children[i + 1..].iter().find_map(|h| if let Child::E(x) = h { resolve::is_block(x).then(|| x.is("p")) } else { None }));
            next == Some(false)
        });
        if !resolve::mark_change(x).is_some_and(resolve::deletes) || !gone.iter().all(|g| *g) && alone() {
            o.push('\u{b6}');
        }
    }
    v
}
/// At one side or the other of the end of a field or a link is the same: see `tried`.
pub(super) fn text(e: &Editor) -> Vec<String> {
    seen_as(e, Level::Text, true)
}
pub(super) fn decided(e: &mut Editor, accept: bool) -> Vec<String> {
    let steps = e.undo_step_count();
    let s = (e.start(), e.start());
    let _ = e.resolve_all_changes(s, accept);
    let o = text(e);
    if e.undo_step_count() != steps {
        e.undo(false);
    }
    o
}
pub(super) fn struck_row(x: &Elem, any: bool) -> bool {
    x.is("tcPr") && x.child("cellDel").is_some() || x.is("trPr") && x.child("del").is_some_and(|m| any || m.attr("author").as_deref() == Some(ME)) || x.elems().any(|x| struck_row(x, any))
}
/// Decides on all the changes going through them, on some and then on the rest, or on those of this author.
fn bit_by_bit(e: &mut Editor, how: u8, accept: bool, dice: &mut Dice) -> Result<(), (String, String)> {
    let start = |e: &Editor| (e.start(), e.start());
    let wrong = |e: &Editor, w: String| (format!("deciding {how}"), format!("{w} {:?}", text(e)));
    match how {
        0 => {
            let mut s = start(e);
            for _ in 0..500 {
                let Some(x) = e.next_change(s.1, if dice.roll(2) == 0 { 1 } else { -1 }) else { break };
                s = e.decide(x, accept).map_err(|w| wrong(e, w))?;
            }
        }
        1 => {
            let some: Vec<ListedChange> = e.list_changes().into_iter().filter(|_| dice.roll(2) == 0).collect();
            // Under one that is decided there may be another, that of who put what was changed.
            let mut v = some;
            for _ in 0..5 {
                if !v.is_empty() {
                    e.resolve_changes(start(e), &v, accept).map_err(|w| wrong(e, w))?;
                }
                v = e.list_changes();
            }
        }
        _ => {
            // With a deleted note come back its own.
            for _ in 0..3 {
                let v: Vec<ListedChange> = e.list_changes().into_iter().filter(|c| c.author == ME).collect();
                if !v.is_empty() {
                    e.resolve_changes(start(e), &v, accept).map_err(|w| wrong(e, w))?;
                }
            }
        }
    }
    if how < 2 && !e.list_changes().is_empty() {
        return Err(wrong(e, format!("there are more {:?}", e.list_changes().iter().map(|c| (c.kind, c.of, c.text.clone(), c.author.clone())).collect::<Vec<_>>())));
    }
    Ok(())
}
/// The same documents with what is edited in a note, in a header or in a text box.
fn all_bodies() -> Vec<(&'static str, Vec<u8>)> {
    let mut v: Vec<_> = bodies().into_iter().map(|(n, b)| (n, bytes_of(&b))).collect();
    let words = |a: &str| format!("{}{}", p(&format!("{}{}{}{}", r(a), rr("<w:b/>", "b c"), by("del", "Ana", &r("de")), by("ins", "Ana", &r("f")))), p(&r("gh")));
    v.push(("in a text box", bytes_of(&p(&format!("{}{}", r("z"), text_box(&words("a")))))));
    let put = |b: Vec<u8>, part: &str, from: &str, to: &str| {
        let mut q = Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part(part).unwrap().to_vec()).unwrap();
        assert!(x.contains(from), "{x}");
        q.set(part, x.replacen(from, to, 1).into_bytes());
        q
    };
    v.push(("in a note", put(bytes_of(&p(&format!("{}{NOTE}", r("z")))), "word/footnotes.xml", &p(&format!("<w:r><w:footnoteRef/></w:r>{}", r("n"))), &words("a")).write().unwrap()));
    const M: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let mut q = put(bytes_of(&p(&r("z"))), "word/document.xml", "<w:sectPr/>", "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdH\"/></w:sectPr>");
    let id = ooxml::parts::add_part(&mut q, "word/document.xml", "word/header9.xml", format!("<w:hdr xmlns:w=\"{M}\">{}</w:hdr>", words("a")).into_bytes(), "header", "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml").unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    q.set("word/document.xml", x.replace("rIdH", &id).into_bytes());
    v.push(("in a header", q.write().unwrap()));
    v
}
/// A line without anything more or less does not lose any text.
pub(super) fn solid(v: &[String]) -> Vec<String> {
    let one = |x: &String| {
        // Also within a note or a box, that go in one line.
        let mut x = x.replace("<note P /", "<note ").replace("<drawing P /", "<drawing ");
        while x.contains("/P /") {
            x = x.replace("/P /", "/");
        }
        x.replace("/P >", ">")
    };
    v.iter().filter(|x| x.trim() != "P").map(one).collect()
}
/// The prompt of a field of a form is at so many letters, or fewer.
fn by_prompt(e: &Editor, q: TextPos, reach: u32) -> bool {
    let mut prompt = HashSet::new();
    e.root(q.p).find(q.p).unwrap().walk(&mut |x| {
        if x.is("sdt") && x.child("sdtPr").is_some_and(|r| r.child("showingPlcHdr").is_some()) {
            x.walk(&mut |y| {
                prompt.insert(y.id);
            });
        }
    });
    runs(&e.fonts(q.p)).any(|(i, x)| x.id != 0 && prompt.contains(&x.id) && i <= q.i + reach && q.i <= i + x.len + reach)
}
/// What went wrong with a chain, and the edits up to there.
fn chain(name: &str, bytes: &[u8], all: &[Edit], seed: u64, steps: usize) -> Option<(String, String)> {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut done: Vec<String> = vec![];
    let r = guarded(|| {
        let (mut e, mut plain) = (open(bytes), open(bytes));
        e.doc.track_changes = true;
        let (before, start) = (decided(&mut open(bytes), false), text(&e));
        let inside = name.starts_with("in a ");
        let of_others = name.contains("of others") || name == "move";
        for _ in 0..steps * 3 {
            if done.len() >= steps || e.ids.len() > 60 {
                break;
            }
            // Nothing that follows a struck out table can be joined to what is before it, and what is written in
            // it, or in a struck out column, keeps its row or column.
            if struck_row(&e.tree.root, !of_others) {
                break;
            }
            let (ours, theirs) = (keyed(&e, inside), keyed(&plain, inside));
            let x = &all[dice.roll(all.len())];
            // Those that make another text beside the one that is edited.
            if inside && ["footnote", "endnote", "shape", "text box"].iter().any(|n| x.name.contains(n)) {
                continue;
            }
            let from = dice.roll(theirs.len());
            let to = if x.on == On::Caret || (x.on == On::Any && dice.roll(2) == 0) { from } else { (from + dice.roll(6)).min(theirs.len() - 1) };
            // Searching goes over what is seen on the page, that has what is struck out in the middle of a
            // word; and what is hidden is not seen, so its places cannot be told apart.
            if ["replace", "hide"].iter().any(|n| x.name.starts_with(n)) {
                continue;
            }
            if !x.recorded || (x.on == On::Selection) != (from != to) && x.on != On::Any || of_others && ["move par", "sort", "table to"].iter().any(|n| x.name.starts_with(n)) {
                continue;
            }
            // With what somebody had struck out already, only where there is one place alone to be.
            if [from, to].iter().any(|k| theirs.iter().filter(|t| t.0 == theirs[*k].0).count() > 1) {
                continue;
            }
            let mut like = |k: usize| {
                // Nor in a control whose text is all struck out, if it is not in one.
                let held = |e: &Editor, p: u32| e.path(p).map_or(0, |c| (1..c.len()).filter(|k| e.root(p).at_path(&c[..*k]).is_some_and(|x| x.is("sdt"))).count());
                let at = held(&plain, theirs[k].1.p);
                let v: Vec<TextPos> = ours.iter().filter(|o| o.0 == theirs[k].0 && held(&e, o.1.p) == at).map(|o| o.1).collect();
                // Deleting letter by letter goes over what is struck out without deleting more: beside it,
                // at the side of the letter that goes.
                match x.name {
                    n if n.starts_with("backspace") => v.first().copied(),
                    n if n.starts_with("delete") && x.on == On::Caret => v.last().copied(),
                    _ => (!v.is_empty()).then(|| v[dice.roll(v.len())]),
                }
            };
            let (Some(a), Some(b)) = (like(from), like(to)) else {
                // In a row that somebody had deleted, before or after what is struck out is the same place; and a
                // control that is all struck out is still there.
                if name == "rows of others" || ours.iter().any(|o| o.0 == theirs[from].0) && ours.iter().any(|o| o.0 == theirs[to].0) {
                    continue;
                }
                return Some(("a place that is not there".into(), format!("{:?} {:?} or {:?} after {done:?}\n   is     {:?}\n   should {:?}", x.name, theirs[from].0, theirs[to].0, text(&e), text(&plain))));
            };
            // A copy of what is struck out, or at the edge of a field, has its own tests.
            let struck = ours.len() != ours.iter().map(|o| &o.0).collect::<HashSet<_>>().len();
            if struck && ["paste a paragraph", "paste it all", "link", "no link", "drag"].iter().any(|n| x.name.starts_with(n)) || name == "merged cells" && x.name == "no column" {
                continue;
            }
            // A few letters more, or the word, may be beyond something struck out.
            let several = ["three", "word", "and letter", "and go on"].iter().any(|n| x.name.contains(n)) && !x.name.starts_with("paste");
            if several && (from.saturating_sub(8)..(from + 9).min(theirs.len())).any(|k| ours.iter().filter(|o| o.0 == theirs[k].0).count() > 1) {
                continue;
            }
            // What is typed in the prompt of a field of a form, or beside it, takes its place; after something
            // struck out it is no longer beside it, and it goes there.
            let reach = if several { 8 } else { 0 };
            if [from, to].iter().any(|k| by_prompt(&plain, theirs[*k].1, reach)) {
                continue;
            }
            // What is done to whole paragraphs is done to those that are seen, although their end is struck
            // out: joined, they are only one.
            const LETTERS: [&str; 18] = ["letters", "write", "backspace", "delete", "cut", "enter", "line break", "page number", "date", "footnote", "endnote", "paste a word", "paste lines", "paste html", "bold", "hide", "clear", "language"];
            let first = home(&e, inside);
            let story: Vec<u32> = e.ids.iter().copied().filter(|p| e.same_story(first, *p)).collect();
            let nth = |p: u32| story.iter().position(|x| *x == p).unwrap_or(0);
            let (first, last) = (nth(a.p).min(nth(b.p)), nth(a.p).max(nth(b.p)));
            let joined = (first.saturating_sub(1)..=last).any(|k| resolve::mark_change(e.root(story[k]).find(story[k]).unwrap()).is_some_and(resolve::deletes));
            if joined && !(x.name == "tab" || LETTERS.iter().any(|n| x.name.starts_with(n))) {
                continue;
            }
            let order = |q: TextPos| (e.order[&q.p], q.i);
            let (a, b) = if from == to { (a, a) } else if order(a) <= order(b) { (a, b) } else { (b, a) };
            let put = |e: &mut Editor, s: Selection| {
                let s = if s.0 == s.1 { s } else { e.spread(s) };
                (x.make)(e, s)
            };
            let say = |done: &[String]| format!("{} @{:?}-{:?} after {done:?}", x.name, theirs[from].0, theirs[to].0);
            let (now, was) = (e.done.len(), plain.done.len());
            let (q, r) = (put(&mut plain, (theirs[from].1, theirs[to].1)), put(&mut e, (a, b)));
            let back = |e: &mut Editor, n: usize| while e.done.len() > n { e.undo(false); };
            if e.unrecorded || q.is_err() || r.is_err() {
                e.unrecorded = false;
                let one = match (&q, &r) {
                    (Err(p), Ok(_)) => p != "none",
                    (Ok(_), Err(t)) => !t.starts_with("desactiva") && t != "none",
                    _ => false,
                };
                if one {
                    return Some(("only one can be done".into(), format!("{} {:?} {:?}", say(&done), q.err(), r.err())));
                }
                back(&mut e, now);
                back(&mut plain, was);
                continue;
            }
            let said = say(&done);
            if std::env::var("ONE").is_ok() {
                let x = |e: &Editor| { let mut o = String::new(); e.tree.root.write(&mut o); o.replace("w:rsidR=\"00A1\"", "").replace("xml:space=\"preserve\"", "").replace("w:author=", "") };
                println!("\n>> {said}\n tracked {a:?} {b:?} {}\n plain {:?} {:?} {}", x(&e), theirs[from].1, theirs[to].1, x(&plain));
            }
            done.push(format!("{} @{:?}-{:?}", x.name, theirs[from].0, theirs[to].0));
            let s = r.unwrap();
            e.close_step();
            plain.close_step();
            if !e.exists(s.0) || !e.exists(s.1) {
                return Some(("cursor nowhere".into(), said));
            }
            for accept in [true, false] {
                let (is, should) = (decided(&mut e, accept), if accept { decided(&mut plain, true) } else { before.clone() });
                if is != should {
                    let what = if solid(&is) == solid(&should) { ", empty lines" } else { "" };
                    return Some((format!("{}{what}", if accept { "accept" } else { "reject" }), format!("{said}\n   is     {is:?}\n   should {should:?}\n   marked {:?}", text(&e))));
                }
            }
            // Now and then, a step back; and sometimes, on again.
            if dice.roll(4) == 0 {
                let with = text(&e);
                let (n, m) = (e.done.len(), plain.done.len());
                back(&mut e, now);
                back(&mut plain, was);
                if dice.roll(2) == 0 {
                    while e.done.len() < n && e.undo(true).is_some() {}
                    while plain.done.len() < m && plain.undo(true).is_some() {}
                    if text(&e) != with {
                        return Some(("redo".into(), said));
                    }
                } else {
                    done.push("undo".into());
                }
            }
        }
        for (what, done_so) in [("one by one", 0), ("by halves", 1), ("only mine", 2)] {
            for accept in [true, false] {
                if what == "only mine" && (accept || ["own changes", "marks of others"].contains(&name)) {
                    continue;
                }
                let should = if what == "only mine" { start.clone() } else { decided(&mut e, accept) };
                let n = e.done.len();
                if let Err(w) = bit_by_bit(&mut e, done_so, accept, &mut dice) {
                    return Some((w.0, format!("{} after {done:?}", w.1)));
                }
                let is = text(&e);
                while e.done.len() > n {
                    e.undo(false);
                }
                // One that was cut in two is the same.
                let apart = |v: &[String]| v.iter().map(|x| x.replace("<ins>", "").replace("<moveTo>", "").replace("<del>", "").replace("~~", "")).collect::<Vec<_>>();
                let same = if what == "only mine" { apart(&is) == apart(&should) } else { is == should };
                if !same {
                    let letters = |v: &[String]| v.concat().replace("P ", "").replace(['(', ')'], "");
                    let what = if letters(&is) == letters(&should) || solid(&is) == solid(&should) { format!("{what}, empty lines") } else { what.into() };
                    return Some((format!("{what}, {accept}"), format!("after {done:?}\n   is     {is:?}\n   should {should:?}\n   marked {:?}", text(&e))));
                }
            }
        }
        let (end, n) = (text(&e), e.done.len());
        while e.undo(false).is_some() {}
        if text(&e) != start {
            return Some(("undo of all".into(), format!("{done:?}")));
        }
        while e.done.len() < n && e.undo(true).is_some() {}
        (text(&e) != end).then(|| ("redo of all".into(), format!("{done:?}")))
    });
    r.unwrap_or_else(|p| Some(("panic".into(), format!("{p} after {done:?}"))))
}
/// So many of each document; what went wrong, by kind and by the edit that did it.
fn chains(seeds: std::ops::Range<u64>, steps: usize, body: Option<&str>) -> Vec<(String, String)> {
    let bodies: Vec<_> = all_bodies().into_iter().filter(|b| body.is_none_or(|x| b.0 == x)).collect();
    let next = std::sync::atomic::AtomicU64::new(seeds.start * bodies.len() as u64);
    let end = seeds.end * bodies.len() as u64;
    let threads = std::env::var("THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or(3);
    std::thread::scope(|s| {
        let hands: Vec<_> = (0..threads).map(|_| s.spawn(|| {
            let (all, mut o) = (edits(), vec![]);
            loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if k >= end {
                    return o;
                }
                let (name, bytes) = &bodies[(k % bodies.len() as u64) as usize];
                if let Some((what, said)) = chain(name, bytes, &all, k + 1, steps) {
                    o.push((what, format!("{name} #{k} {said}")));
                }
            }
        })).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}
/// Many of them: `CHAINS` of each document, of `STEPS` edits.
#[test]
#[ignore]
fn chains_all() {
    if std::env::var("PANICS").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let env = |n: &str| std::env::var(n).ok();
    let n = env("CHAINS").and_then(|n| n.parse().ok()).unwrap_or(400);
    let mut v = chains(0..n, env("STEPS").and_then(|n| n.parse().ok()).unwrap_or(6), env("BODY").as_deref());
    v.sort_by_key(|x| (x.0.clone(), x.1.len()));
    let mut by: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    v.iter().for_each(|(a, b)| by.entry(a).or_default().push(b));
    for (k, v) in by {
        println!("== {k}: {}", v.len());
        v.iter().take(env("EXAMPLES").and_then(|n| n.parse().ok()).unwrap_or(5)).for_each(|x| println!("  @{x}"));
    }
}
/// A few, always the same.
#[test]
fn one_edit_after_another() {
    let v: Vec<_> = chains(0..6, 5, None).into_iter().filter(|x| !x.0.contains("empty lines")).collect();
    assert!(v.is_empty(), "{} wrong\n{}", v.len(), v.iter().take(5).map(|x| format!("{}: {}", x.0, x.1)).collect::<Vec<_>>().join("\n"));
}
/// One alone: `ONE`, its number.
#[test]
#[ignore]
fn chains_one() {
    let k: u64 = std::env::var("ONE").unwrap().parse().unwrap();
    let all = all_bodies();
    let (name, bytes) = &all[(k % all.len() as u64) as usize];
    println!("{name} {:?}", chain(name, bytes, &edits(), k + 1, 6));
}
