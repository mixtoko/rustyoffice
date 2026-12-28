//! Somebody at work with the changes tracked: letters that follow one another, over what is struck
//! out too, words deleted half way, paragraphs moved, tables and lists. The same is done without
//! tracking: accepting all leaves that, and rejecting all the document of before.
use super::tracked_chain_tests::*;
use super::tracked_wide_tests::*;
use super::*;

fn documents() -> Vec<(&'static str, String)> {
    let num = |l: u8, t: &str| pp(&format!("<w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"1\"/></w:numPr>"), &r(t));
    let two = |a: &str, b: &str| format!("{}{}", cell("", &p(&r(a))), cell("", &p(&r(b))));
    vec![
        ("words", format!("{}{}{}", p(&format!("{}{}{}", r("one two th"), rr("<w:b/>", "ree fo"), r("ur five"))), p(&r("six seven")), p(&r("eight. nine")))),
        ("struck", format!("{}{}", p(&format!("{}{}{}{}{}", r("one "), by("del", "Ana", &r("two gone ")), r("three "), by("ins", "Ana", &r("new ")), r("four"))), p(&format!("{}{}", r("five"), by("del", ME, &r(" six")))))),
        ("list", format!("{}{}{}{}{}", p(&r("ab cd")), num(0, "one two"), num(1, "three"), num(0, "four"), p(&r("ef")))),
        ("table", format!("{}{}{}", p(&r("ab cd")), table(2, &[two("one two", "three"), two("four", "five six"), two("", "seven")]), p(&r("ef gh")))),
    ]
}
/// Presses a key until something of what is seen is gone, as what is struck out is gone over.
fn erase(e: &mut Editor, mut s: Selection, d: i32) -> R<Selection> {
    let (was, mut still) = (decided(e, true), 0);
    for _ in 0..80 {
        let n = e.delete_forward(s.1, d, false)?;
        still = if n == s { still + 1 } else { 0 };
        if decided(e, true) != was || still > 2 {
            return Ok(n);
        }
        s = n;
    }
    Ok(s)
}
/// The paragraphs with their marks and the selection, to look at.
fn lines(e: &Editor, s: Selection) -> String {
    let one = |p: &u32| {
        let (t, f) = (e.logical(*p), e.fonts(*p));
        let mut o = String::new();
        for i in 0..=t.len() as u32 {
            if s.0 == (TextPos { p: *p, i }) { o.push('[') }
            if s.1 == (TextPos { p: *p, i }) { o.push(']') }
            if let Some(c) = t.get(i as usize..i as usize + 1) {
                o += c;
                if runs(&f).any(|(a, x)| x.deleted && a <= i && i < a + x.len) { o.push('\u{335}') }
            }
        }
        o + if e.mark_is_deleted(*p) { "-¶" } else if resolve::mark_change(e.root(*p).find(*p).unwrap()).is_some() { "+¶" } else { "¶" }
    };
    e.ids.iter().map(one).collect::<Vec<_>>().join(" ")
}
const KINDS: usize = 16;
/// Whether it has a place here. Typing over the letters there are stops at the end of the paragraph, though it is
/// struck out.
fn fits(e: &Editor, s: Selection, k: usize) -> bool {
    match k {
        11 => e.in_table(s.1.p),
        13 => s.0 != s.1 && e.copy_to_cut(s).is_some(),
        15 => s.0.p == s.1.p && !e.mark_is_deleted(s.1.p),
        _ => true,
    }
}
/// Something that is done; `None`, if it has no place here.
fn act(e: &mut Editor, s: Selection, k: usize, n: usize) -> Option<R<Selection>> {
    let caret = s.0 == s.1;
    let word = ["x", "yz", "uvw", "k m", " q", "r "][n % 6];
    Some(match k {
        0..=2 => word.chars().try_fold(s, |s, c| if k == 2 { e.write_on_words(s, &c.to_string(), &[]) } else { e.write(s, &c.to_string(), &[]) }),
        3 | 4 if caret => (0..=n % 3).try_fold(s, |s, _| erase(e, s, -1)),
        5 if caret => (0..=n % 3).try_fold(s, |s, _| erase(e, s, 1)),
        3 if !caret => e.delete(s),
        4 if !caret => e.delete_words(s, true),
        5 if !caret => e.delete_words(s, false),
        6 | 7 => e.split(s),
        8 | 9 => e.move_paragraphs(s, k == 8),
        10 => e.insert_table(s, 2, 2),
        11 => e.in_table(s.1.p).then(|| e.table(s.1, n % 2 == 0, n % 3 == 0))?,
        12 => e.paragraphs_with(s, &ParaFormat::List([Some(true), Some(false), None][n % 3])),
        13 if !caret => {
            let c = e.copy_to_cut(s)?;
            e.cut_words(s).and_then(|s| e.paste_words(s, &c))
        }
        14 => e.format_value(s, &[CharFormat::Bold(n % 2 == 0)]),
        15 => word.chars().try_fold(s, |s, c| e.write_over(s, &c.to_string(), &[])),
        _ => return None,
    })
}
const NAMES: [&str; KINDS] = ["type", "type", "type on words", "backspace", "backspace", "delete", "enter", "enter", "up", "down", "new table", "table", "list", "cut and paste", "bold", "overtype"];

fn session(name: &str, body: &str, seed: u64, steps: usize, only: &[usize]) -> Option<(String, String)> {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let b = bytes_of(body);
    let mut done: Vec<String> = vec![];
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (mut e, mut plain) = (open(&b), open(&b));
        e.doc.track_changes = true;
        // What somebody had struck out is not there at all.
        let _ = plain.resolve_all_changes((plain.start(), plain.start()), true);
        let (first, reject) = (text(&e), decided(&mut open(&b), false));
        let mut now = ((e.start(), e.start()), (plain.start(), plain.start()));
        for _ in 0..steps {
            // What follows a struck out table cannot be joined to what is before it.
            if struck_row(&e.tree.root, true) {
                break;
            }
            let k = only[dice.roll(only.len())];
            let n = dice.roll(60);
            if dice.roll(6) == 0 {
                e.author = ["Ana", ME][dice.roll(2)].into();
                done.push(format!("as {}", e.author));
            }
            if dice.roll(3) > 0 {
                let (ours, theirs) = (keyed(&e, false), keyed(&plain, false));
                let from = dice.roll(theirs.len());
                let to = if dice.roll(2) == 0 { from } else { (from + dice.roll(9)).min(theirs.len() - 1) };
                let mut like = |k: usize| {
                    let celled = plain.in_table(theirs[k].1.p);
                    let v: Vec<TextPos> = ours.iter().filter(|o| o.0 == theirs[k].0 && e.in_table(o.1.p) == celled).map(|o| o.1).collect();
                    (!v.is_empty()).then(|| v[dice.roll(v.len())])
                };
                let (Some(a), Some(b)) = (like(from), like(to)) else {
                    return Some(("a place that is not there".into(), format!("{:?}\n   is     {:?}\n   should {:?}", theirs[from].0, text(&e), text(&plain))));
                };
                let order = |q: TextPos| (e.order[&q.p], q.i);
                let (a, b) = if from == to { (a, a) } else if order(a) <= order(b) { (a, b) } else { (b, a) };
                now = ((a, b), (theirs[from].1, theirs[to].1));
                if from != to {
                    now = (e.spread(now.0), plain.spread(now.1));
                }
                e.cursor_left();
                plain.cursor_left();
                done.push(format!("at {:?}..{:?}", theirs[from].0, theirs[to].0));
            }
            if !fits(&e, now.0, k) || !fits(&plain, now.1, k) {
                continue;
            }
            if std::env::var("TRACE").is_ok() {
                println!("-- with\n   plain   {}\n   tracked {}", lines(&plain, now.1), lines(&e, now.0));
            }
            let (steps_e, steps_p) = (e.done.len(), plain.done.len());
            let (Some(q), Some(r)) = (act(&mut plain, now.1, k, n), act(&mut e, now.0, k, n)) else { continue };
            done.push(format!("{} {n}", NAMES[k]));
            if q.is_err() || r.is_err() || e.unrecorded {
                e.unrecorded = false;
                while e.done.len() > steps_e { e.undo(false); }
                while plain.done.len() > steps_p { plain.undo(false); }
                done.push(format!("no: {:?} {:?}", q.as_ref().err(), r.as_ref().err()));
                if q.is_ok() != r.is_ok() && !r.is_err_and(|x| x.starts_with("desactiva")) {
                    return Some((format!("only one can be done, {}", NAMES[k]), String::new()));
                }
                now = ((e.start(), e.start()), (plain.start(), plain.start()));
                continue;
            }
            now = (r.unwrap(), q.unwrap());
            if std::env::var("TRACE").is_ok() {
                println!("{}\n   plain   {}\n   tracked {}", done.join(" | "), lines(&plain, now.1), lines(&e, now.0));
            }
            for accept in [true, false] {
                let (is, should) = (decided(&mut e, accept), if accept { decided(&mut plain, true) } else { reject.clone() });
                if is != should {
                    let what = if solid(&is) == solid(&should) { ", empty lines" } else { "" };
                    return Some((format!("{} {}{what}", if accept { "accept" } else { "reject" }, NAMES[k]), format!("\n   is     {is:?}\n   should {should:?}\n   marked {:?}", text(&e))));
                }
            }
            let (x, y) = (before(&e, now.0.1), before(&plain, now.1.1));
                if x != y {
                return Some((format!("cursor, {}", NAMES[k]), format!("{x:?} {y:?}\n   marked {:?}", text(&e))));
            }
        }
        while e.undo(false).is_some() {}
        (text(&e) != first).then(|| ("undo of all".into(), String::new()))
    }));
    let r = r.unwrap_or_else(|p| Some(("panic".into(), format!("{:?}", p.downcast_ref::<String>().cloned().or(p.downcast_ref::<&str>().map(|s| s.to_string()))))));
    r.map(|(a, b)| (a, format!("{name} {seed}: {}{b}", done.join(" | "))))
}
fn sessions(seeds: std::ops::Range<u64>, steps: usize, only: &[usize]) -> Vec<(String, String)> {
    let next = std::sync::atomic::AtomicU64::new(seeds.start);
    let threads = std::env::var("THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or(3);
    std::thread::scope(|s| {
        let hands: Vec<_> = (0..threads).map(|_| s.spawn(|| {
            let (docs, mut o) = (documents(), vec![]);
            loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if k >= seeds.end {
                    return o;
                }
                let (name, body) = &docs[(k % docs.len() as u64) as usize];
                o.extend(session(name, body, k + 1, steps, only));
            }
        })).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}
/// A few, always the same.
#[test]
fn somebody_at_work() {
    let v = sessions(0..400, 6, &(0..KINDS).collect::<Vec<_>>());
    assert!(v.is_empty(), "{} wrong\n{}", v.len(), v.iter().take(5).map(|x| format!("{}: {}", x.0, x.1)).collect::<Vec<_>>().join("\n"));
}
/// What there is after accepting and after rejecting all.
fn both(e: &mut Editor) -> (String, String) {
    let one = |v: Vec<String>| v.join("|").replace("P ", "").trim_end_matches('|').to_string();
    (one(decided(e, true)), one(decided(e, false)))
}
fn at(e: &Editor, p: usize, i: u32) -> TextPos {
    TextPos { p: e.ids[p], i }
}
fn tracked(body: &str) -> Editor {
    let mut e = open(&bytes_of(body));
    e.doc.track_changes = true;
    e
}
fn plain(v: &[&str]) -> String {
    v.iter().map(|t| p(&r(t))).collect()
}
#[test]
fn a_section_before_a_heading_goes_when_it_is_rejected() {
    let mut e = tracked(&(pp("<w:pStyle w:val=\"H1\"/>", &r("ab")) + &p(&r("cd"))));
    let s = at(&e, 0, 0);
    e.section_break((s, s)).unwrap();
    assert_eq!(both(&mut e), (" | section|ab|cd".into(), "ab|cd".into()));
}
/// Going back over a struck out end, in a list, is not being at the start of the item.
#[test]
fn backspace_goes_on_past_a_struck_out_end_of_a_list() {
    let num = |t: &str| pp("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>", &r(t));
    let mut e = tracked(&(num("one") + &num("two")));
    let mut s = e.delete_onwards((at(&e, 0, 2), at(&e, 1, 1))).unwrap();
    for _ in 0..4 {
        s = e.delete_forward(s.1, -1, false).unwrap();
    }
    assert_eq!(both(&mut e), ("owo".into(), "one|two".into()));
    assert!(e.ids.iter().all(|p| e.paragraph(*p).unwrap().prop.num.is_some()));
}
/// An empty line after an end that was struck out already ends the line now.
#[test]
fn a_line_ended_again_stays_ended() {
    let mut e = tracked(&plain(&["one two", "three"]));
    let mut s = (at(&e, 0, 4), at(&e, 1, 0));
    for _ in 0..3 {
        s = e.split(s).unwrap();
    }
    assert_eq!(both(&mut e).0, "one |||three");
    let s = e.write((at(&e, 0, 3), at(&e, 2, 0)), "x", &[]).unwrap();
    assert_eq!((both(&mut e), before(&e, s.1)), (("onex||three".into(), "one two|three".into()), "onex".into()));
}
/// The line that somebody else made of two moves whole, and nothing is joined to the last one.
#[test]
fn joined_lines_move_as_one() {
    let mut e = tracked(&plain(&["one", "two", "three", "four"]));
    e.author = "Ana".into();
    e.delete((at(&e, 0, 3), at(&e, 1, 0))).unwrap();
    e.author = ME.into();
    let s = (at(&e, 1, 1), at(&e, 1, 1));
    let s = e.move_paragraphs(s, false).unwrap();
    assert_eq!((both(&mut e), before(&e, s.1)), (("three|onetwo|four".into(), "one|two|three|four".into()), "threeonet".into()));

    let mut e = tracked(&plain(&["one", "two", "three", "four"]));
    e.delete((at(&e, 1, 3), at(&e, 3, 4))).unwrap();
    let s = (at(&e, 0, 1), at(&e, 0, 1));
    e.move_paragraphs(s, false).unwrap();
    assert_eq!(both(&mut e), ("two|one".into(), "one|two|three|four".into()));
}
#[test]
fn a_new_table_does_not_cut_a_joined_line() {
    let mut e = tracked(&plain(&["one", "two", "three"]));
    let s = e.delete((at(&e, 0, 2), at(&e, 1, 1))).unwrap();
    e.insert_table(s, 1, 1).unwrap();
    assert_eq!(both(&mut e), ("onwo|[|row |cell ||]|three".into(), "one|two|three".into()));
}
/// Over the end of a line and all of a table, what is written does not take the line after it.
#[test]
fn typing_over_a_table_of_somebody_else() {
    let mut e = tracked(&plain(&["one", "two", "three"]));
    let s = e.delete((at(&e, 0, 2), at(&e, 1, 1))).unwrap();
    e.insert_table(s, 1, 1).unwrap();
    e.author = "Ana".into();
    let s = e.spread((at(&e, 1, 2), at(&e, 2, 0)));
    e.write(s, "x", &[]).unwrap();
    assert_eq!(both(&mut e), ("onwx|three".into(), "one|two|three".into()));
}
/// Cells that were replaced are copied as they are seen.
#[test]
fn cells_pasted_twice_have_no_empty_lines() {
    let mut e = tracked(&table(2, &[format!("{}{}", cell("", &p(&r("one"))), cell("", &p(&r("two"))))]).replace("</w:tbl>", "</w:tbl><w:p/>"));
    for _ in 0..3 {
        let n = e.ids.iter().rposition(|p| e.in_table(*p)).unwrap();
        let s = (at(&e, 0, 0), at(&e, n, 1));
        let c = e.copy_to_cut(s).unwrap();
        let s = e.cut_words(s).unwrap();
        e.paste_words(s, &c).unwrap();
    }
    assert_eq!(both(&mut e), ("[|row |cell |one|cell |two|]|".trim_end_matches('|').into(), "[|row |cell |one|cell |two|]".into()));
}
/// The space that is left over is looked for past what is struck out, and so are the ends of a word.
#[test]
fn whole_words_beside_what_is_struck_out() {
    let body = p(&format!("{}{}{}", r("one "), by("del", "Ana", &r("two ")), r("three four")));
    let mut e = tracked(&body);
    let s = (at(&e, 0, 8), at(&e, 0, 13));
    let s = e.delete_words(s, true).unwrap();
    assert_eq!(both(&mut e).0, "one four");
    e.write_on_words(s, "x", &[]).unwrap();
    assert_eq!(both(&mut e).0, "one x four");
    // A word that has taken the place of another goes with its space too.
    let mut e = tracked(&p(&r("one two three")));
    let s = e.write((at(&e, 0, 4), at(&e, 0, 7)), "new", &[]).unwrap();
    let from = e.word_around(TextPos { i: s.1.i - 1, ..s.1 }).unwrap();
    e.delete_words(from, true).unwrap();
    assert_eq!(both(&mut e), ("one three".into(), "one two three".into()));
}
/// Many of them: `SEEDS`, of `STEPS`; with `KINDS`, only those.
#[test]
#[ignore]
fn sessions_all() {
    if std::env::var("PANICS").is_err() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    let env = |n: &str, d: u64| std::env::var(n).ok().and_then(|n| n.parse().ok()).unwrap_or(d);
    let only: Vec<usize> = std::env::var("KINDS").map_or((0..KINDS).collect(), |k| k.split(',').map(|k| k.parse().unwrap()).collect());
    let v = sessions(env("FROM", 0)..env("FROM", 0) + env("SEEDS", 2000), env("STEPS", 6) as usize, &only);
    let mut by: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    v.iter().for_each(|(a, b)| by.entry(a).or_default().push(b));
    for (k, mut v) in by {
        v.sort_by_key(|x| x.len());
        println!("== {k}: {}", v.len());
        v.iter().take(env("EXAMPLES", 3) as usize).for_each(|x| println!("  @{x}"));
    }
}
/// One alone: `ONE`, its number, step by step.
#[test]
#[ignore]
fn sessions_one() {
    let env = |n: &str| std::env::var(n).ok();
    let docs = documents();
    if let Some(k) = env("ONE").and_then(|k| k.parse::<u64>().ok()) {
        let (name, body) = &docs[((k - 1) % docs.len() as u64) as usize];
        let only: Vec<usize> = env("KINDS").map_or((0..KINDS).collect(), |k| k.split(',').map(|k| k.parse().unwrap()).collect());
        println!("{:?}", session(name, body, k, env("STEPS").map_or(6, |n| n.parse().unwrap()), &only));
        return;
    }
    let mut e = open(&bytes_of(&docs.iter().find(|d| Some(d.0) == env("DOC").as_deref()).unwrap().1));
    e.doc.track_changes = env("PLAIN").is_none();
    if !e.doc.track_changes {
        let _ = e.resolve_all_changes((e.start(), e.start()), true);
    }
    let mut s = (e.start(), e.start());
    for o in env("DO").unwrap().split('|') {
        let (k, a) = o.split_once(' ').unwrap_or((o, ""));
        let r = match k {
            "at" => {
                let v: Vec<usize> = a.split(' ').map(|n| n.parse().unwrap()).collect();
                e.cursor_left();
                let at = |p: usize, i: usize| TextPos { p: e.ids[p], i: i as u32 };
                Ok((at(v[0], v[1]), at(v[2], v[3])))
            }
            "raw" => e.delete_forward(s.1, a.parse().unwrap(), false),
            "author" => {
                e.author = a.into();
                Ok(s)
            }
            _ => {
                let (k, n) = (k.parse().unwrap(), a.parse().unwrap());
                act(&mut e, s, k, n).unwrap()
            }
        };
        println!("{o}: {r:?}\n   {:?}\n   {:?}", text(&e), decided(&mut e, true));
        s = r.unwrap_or(s);
        if e.exists(s.1) {
            println!("   par {} at {}, {:?}", e.ids.iter().position(|p| *p == s.1.p).unwrap(), s.1.i, before(&e, s.1));
        }
    }
}
