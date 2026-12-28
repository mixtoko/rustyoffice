//! Which boxes of a form show just what their field says, so that whoever signs the file sees
//! what any other program does. It is only said of what is understood whole: the appearance has to
//! be, byte for byte, the one that would be made here from the value, with letters that cannot be
//! others, all of it in sight. Anything else (another program's drawing, a key not known, a
//! script, a value said twice) is not in the list.
use super::{Found, Kind, Node, Read, Value};
use crate::annots::{get, rect, MAX_ANNOTS};
use crate::field_look::{blank, clean, legible, look, Fonts, Show};
use crate::file::File;
use crate::object::{Dict, Obj, Stream};
use crate::signed::{hidden, same_except};
use crate::Document;
use std::collections::{HashMap, HashSet};

/// What a field or its box may say. With anything else, it may do or show something more.
const KEYS: [&[u8]; 30] = [
    b"Type", b"Subtype", b"Rect", b"P", b"F", b"NM", b"M", b"StructParent", b"H", b"Border", b"BS", b"MK", b"AP", b"AS", b"DA", b"Q", b"FT", b"T", b"TU", b"TM", b"Ff", b"V", b"DV", b"MaxLen", b"Opt", b"I", b"TI", b"Kids", b"Parent", b"Lang",
];
const FORM: [&[u8]; 6] = [b"Fields", b"DR", b"DA", b"Q", b"SigFlags", b"NeedAppearances"];
const LETTERS: [&[u8]; 12] = [
    b"Helvetica", b"Helvetica-Bold", b"Helvetica-Oblique", b"Helvetica-BoldOblique", b"Times-Roman", b"Times-Bold", b"Times-Italic", b"Times-BoldItalic", b"Courier", b"Courier-Bold", b"Courier-Oblique", b"Courier-BoldOblique",
];
/// Longest name of a field compared with the others, and smallest side of a box.
const MAX_NAME: usize = 2000;
const MIN_SIDE: f64 = 4.;
/// How much a box may be over the next one, in points: those of a table share their border.
const TOUCH: f64 = 1.;
/// Pairs of annotations compared in all the file.
const MAX_PAIRS: usize = 1 << 26;

/// The boxes, by the number of their object, whose drawing and whose value say the same.
pub fn agreed(b: &[u8]) -> HashSet<u32> {
    let none = HashSet::new();
    let Ok(doc) = Document::open(b.to_vec(), None) else { return none };
    let f = &doc.file;
    if f.encrypted() {
        return none;
    }
    let read = Read::new(&doc, None);
    let acro = &read.acro;
    // Told to draw them again, a program does it its own way; what a script writes is not known.
    let again = acro.get(b"NeedAppearances").is_some_and(|x| *f.resolve(x) != Obj::Bool(false));
    let whole = read.acro_at.is_none_or(|(n, _)| f.faithful(n)) && only(acro, &FORM);
    // Said twice, some programs take the first form and others the last. And a field that was not
    // looked at may be one of these with another value.
    let one = matches!(f.trailer.get(b"Root"), Some(Obj::Ref(n, _)) if f.faithful(*n)) && f.catalog().0.iter().filter(|x| x.0 == b"AcroForm").count() == 1;
    if again || !whole || !one || read.form.scripts || read.form.xfa || read.form.skipped > 0 {
        return none;
    }
    let mut names: HashMap<Vec<u8>, usize> = HashMap::new();
    for n in &read.every {
        let Some(s) = full_name(f, n) else { return none };
        *names.entry(s).or_default() += 1;
    }
    // And those that only hold others: one may have the name of a field, with another value.
    let mut branches: HashMap<Vec<u8>, HashSet<u32>> = HashMap::new();
    for n in &read.branches {
        let Some(s) = full_name(f, n) else { return none };
        branches.entry(s).or_default().insert(n.num);
    }
    let Some(sight) = in_sight(&doc, &read) else { return none };
    let given = get(f, acro, b"DR").and_then(|dr| get(f, dr.as_dict()?, b"Font").and_then(|x| x.as_dict().cloned()));
    let mut fonts = Fonts::new(given);
    let form_da = fonts.da(f);
    let form_q = get(f, acro, b"Q").and_then(|x| x.as_i64()).unwrap_or(0);
    let mut out = HashSet::new();
    for x in &read.found {
        // Two fields with one name have one value, and here are two.
        let Some(s) = full_name(f, &x.node).filter(|s| names.get(s) == Some(&1)) else { continue };
        // One without a name of its own has that of the field it is in.
        let mut own = Some(&x.node);
        while let Some(n) = own.filter(|n| n.dict().get(b"T").is_none()) {
            own = n.up.as_ref();
        }
        if branches.get(&s).is_some_and(|b| b.iter().any(|n| own.is_none_or(|o| o.num != *n))) {
            continue;
        }
        for k in 0..x.widgets.len() {
            if sight.contains(&x.widgets[k].num) && agrees(f, x, k, &mut fonts, &form_da, form_q).is_some() {
                out.insert(x.widgets[k].num);
            }
        }
    }
    out
}

/// The boxes that are whole inside what is seen of one page, with no other annotation over them.
/// What the page itself has under a box is not looked at: a box without a background of its own
/// is as legible as the page lets it be. `None`: not all of it could be looked at.
fn in_sight(doc: &Document, read: &Read) -> Option<HashSet<u32>> {
    let f = &doc.file;
    let wanted: HashSet<u32> = read.found.iter().flat_map(|x| x.widgets.iter().map(|w| w.num)).collect();
    // The times each one is in a page, and those that are not seen.
    let (mut times, mut out): (HashMap<u32, usize>, HashSet<u32>) = Default::default();
    let mut left = MAX_PAIRS;
    for page in &doc.pages {
        let Some(list) = &page.annots else { continue };
        let list = f.resolve(list);
        let list = list.as_array().unwrap_or_default();
        if list.len() > MAX_ANNOTS || !f.spend(list.len() * 64 + 64) {
            return None;
        }
        // From the last one, which is over the others.
        let mut over: Vec<[f64; 4]> = vec![];
        for a in list.iter().rev() {
            let n = match a {
                Obj::Ref(n, _) => Some(*n),
                _ => None,
            };
            let a = f.resolve(a);
            let Some(d) = a.as_dict() else { continue };
            // What cannot be measured may be anywhere.
            let r = rect(f, d).unwrap_or([f64::MIN, f64::MIN, f64::MAX, f64::MAX]);
            if let Some(n) = n.filter(|n| wanted.contains(n)) {
                *times.entry(n).or_default() += 1;
                left = left.checked_sub(over.len())?;
                let b = page.bbox;
                let inside = r[0] >= b[0] - TOUCH && r[1] >= b[1] - TOUCH && r[2] <= b[2] + TOUCH && r[3] <= b[3] + TOUCH;
                if inside && !over.iter().any(|o| r[2].min(o[2]) - r[0].max(o[0]) > TOUCH && r[3].min(o[3]) - r[1].max(o[1]) > TOUCH) {
                    out.insert(n);
                }
            }
            if !unpainted(d) {
                over.push(r);
            }
        }
    }
    out.retain(|n| times.get(n) == Some(&1));
    Some(out)
}
/// An annotation with nothing to paint: hidden, the window of a comment, or a link without a border.
fn unpainted(d: &Dict) -> bool {
    let link = || matches!(d.get(b"Border"), Some(Obj::Array(a)) if a.len() == 3 && a[2].as_f64() == Some(0.)) && d.get(b"BS").is_none();
    hidden(d) || d.get(b"AP").is_none() && match d.get(b"Subtype").and_then(Obj::as_name) {
        Some(b"Popup") => true,
        Some(b"Link") => link(),
        _ => false,
    }
}

/// Only keys of a list, and none of them twice.
fn only(d: &Dict, keys: &[&[u8]]) -> bool {
    d.0.len() <= keys.len() && d.0.iter().enumerate().all(|(i, (k, _))| keys.contains(&k.as_slice()) && !d.0[..i].iter().any(|x| x.0 == *k))
}
fn full_name(f: &File, n: &Node) -> Option<Vec<u8>> {
    let (mut parts, mut x) = (vec![], Some(n));
    let mut size = 0;
    while let Some(n) = x {
        if let Some(t) = get(f, n.dict(), b"T") {
            let t = t.as_str()?;
            size += t.len();
            if size > MAX_NAME || !f.spend(t.len()) {
                return None;
            }
            parts.push(crate::annots::text(t, MAX_NAME).into_bytes());
        }
        x = n.up.as_deref();
    }
    parts.reverse();
    Some(parts.join(&b'.'))
}
/// An object that says nothing that is not understood here.
fn plain(f: &File, o: &Obj) -> bool {
    !matches!(o, Obj::Ref(n, _) if !f.faithful(*n))
}

/// `Some` if box `k` of a field shows its value.
fn agrees(f: &File, x: &Found, k: usize, fonts: &mut Fonts, form_da: &[u8], form_q: i64) -> Option<()> {
    let w = &*x.widgets[k];
    let sure = |b: bool| b.then_some(());
    // Its box, its field and those it is in: nothing unknown, and the value said once.
    let (mut n, mut values) = (Some(w), 0);
    while let Some(y) = n {
        let d = y.dict();
        sure(f.spend(1024) && f.faithful(y.num) && only(d, &KEYS))?;
        sure(d.0.iter().all(|(k, o)| matches!(&k[..], b"Parent" | b"Kids" | b"P" | b"AP") || plain(f, o)))?;
        let up = match d.get(b"Parent") {
            Some(Obj::Ref(p, _)) => Some(*p),
            Some(_) => return None,
            None => None,
        };
        sure(up == y.up.as_ref().map(|u| u.num))?;
        values += d.get(b"V").is_some() as usize;
        n = y.up.as_deref();
    }
    sure(values <= 1)?;
    let d = w.dict();
    sure(d.get(b"Subtype").and_then(Obj::as_name) == Some(b"Widget"))?;
    // Seen on the screen and on paper; that it is locked does not matter.
    let Some(Obj::Int(flags)) = d.get(b"F") else { return None };
    sure(flags & 4 != 0 && flags & !(4 | 64 | 128 | 512) == 0)?;
    let r = rect(f, d)?;
    sure(r[2] - r[0] >= MIN_SIDE && r[3] - r[1] >= MIN_SIDE)?;
    let v = x.node.look(f, b"V");
    let v = v.as_ref().map_or(&Obj::Null, |v| v.get());

    let mk = get(f, d, b"MK");
    let mk = mk.as_ref().map(|m| m.as_dict().ok_or(())).transpose().ok()?;
    // A box or a caption that a program may draw although there is nothing in it.
    let bare = mk.is_none_or(|m| only(m, &[b"R"]));
    let ap = match d.get(b"AP") {
        None => None,
        Some(Obj::Dict(a)) if only(a, &[b"N"]) => Some(a.get(b"N")?),
        Some(_) => return None,
    };
    let own = w.look(f, b"DA").and_then(|x| x.get().as_str().map(<[u8]>::to_vec));
    let da = own.as_deref().unwrap_or(form_da);
    let q = w.look(f, b"Q").map_or(form_q, |q| q.get().as_i64().unwrap_or(0));
    let mut same = |o: &Obj, show: &Show| -> Option<()> {
        let (made, all) = look(f, d, r, da, q, fonts, show, &|_, _| None)?;
        sure(all && legible(f, mk, da) && equal(f, o, &made))
    };

    if matches!(x.field.kind, Kind::Check | Kind::Radio { .. }) {
        sure(x.node.look(f, b"Opt").is_none() && w.look(f, b"Opt").is_none())?;
        let mine = &x.states[k];
        let value = match v {
            Obj::Null => &b"Off"[..],
            Obj::Name(s) => s,
            _ => return None,
        };
        let on = value == &mine[..];
        // A value that none of its boxes has is of none.
        sure(value == b"Off" || x.groups.iter().any(|g| g == value))?;
        sure(d.get(b"AS").and_then(Obj::as_name) == Some(if on { &mine[..] } else { b"Off" }))?;
        let Some(Obj::Dict(states)) = ap else { return None };
        sure(only(states, &[&mine[..], b"Off"]))?;
        let radio = x.node.whole(f, b"Ff") & (1 << 15) != 0;
        for (name, on) in [(&mine[..], true), (b"Off", false)] {
            match states.get(name) {
                Some(o) => same(o, &Show::Mark(on, radio))?,
                None if on => return None,
                None => {}
            }
        }
        return Some(());
    }
    sure(d.get(b"AS").is_none())?;
    let texts = |v: &Obj| match v {
        Obj::Str(s) => simple(s),
        Obj::Null => true,
        _ => false,
    };
    let list = matches!(x.field.kind, Kind::List { .. }) && x.node.whole(f, b"Ff") & (1 << 17) == 0;
    let (rows, chosen): (Vec<String>, Vec<usize>);
    let (seen, show) = match (&x.field.kind, &x.field.value) {
        (Kind::Text { password: false, lines, most, comb }, Value::Text(s)) => {
            sure(texts(v) && clean(s) == *s)?;
            (s.as_str(), match most {
                Some(m) if *comb => Show::Comb(s, *m),
                _ if *lines => Show::Lines(s),
                _ => Show::Line(s),
            })
        }
        (Kind::List { free: true, .. }, Value::Text(s)) => {
            sure(texts(v) && clean(s) == *s)?;
            (s.as_str(), Show::Line(s))
        }
        (Kind::List { options, .. }, Value::Chosen(c)) => {
            // What is seen of each option is what is kept of it.
            let said = |k: &usize| simple(&x.exports[*k]) && crate::annots::text(&x.exports[*k], usize::MAX >> 8) == options[*k] && clean(&options[*k]) == options[*k];
            sure(c.iter().all(said))?;
            sure(match v {
                Obj::Null => c.is_empty(),
                Obj::Str(_) => c.len() == 1,
                Obj::Array(a) => a.len() == c.len(),
                _ => false,
            })?;
            // Where each program says which ones they are has to be the same.
            if let Some(i) = x.node.look(f, b"I") {
                let i: Vec<i64> = i.get().as_array()?.iter().map(Obj::as_i64).collect::<Option<_>>()?;
                sure(i.iter().copied().eq(c.iter().map(|k| *k as i64)))?;
            }
            sure(w.look(f, b"TI").is_none())?;
            if list {
                rows = options.iter().map(|s| clean(s).replace('\n', " ")).collect();
                chosen = c.clone();
                ("", Show::List(&rows, &chosen))
            } else {
                let s = c.first().map_or("", |k| &options[*k]);
                (s, Show::Line(s))
            }
        }
        _ => return None,
    };
    match ap {
        // Nothing in it, and nothing drawn.
        None => sure(seen.is_empty() && !list && bare),
        Some(o) if seen.is_empty() && !list && bare && plain(f, o) && blank(f, o) => Some(()),
        Some(o) => same(o, &show),
    }
}

/// A text that every program reads the same: without languages inside, and none of the codes that
/// some take for others.
fn simple(b: &[u8]) -> bool {
    match b.strip_prefix(&[0xFE, 0xFF]) {
        Some(u) => u.len() % 2 == 0 && u.chunks_exact(2).all(|c| c != [0, 0x1B] && !(0xD8..0xE0).contains(&c[0])),
        None => b.iter().all(|c| matches!(c, b'\n' | b'\r' | 0x20..=0x7E | 0xA1..=0xAC | 0xAE..)) && !b.starts_with(&[0xEF, 0xBB, 0xBF]) && !b.starts_with(&[0xFF, 0xFE]),
    }
}

/// The appearance of the file is the one made here, and its letters are what they say.
fn equal(f: &File, o: &Obj, made: &Stream) -> bool {
    if !matches!(o, Obj::Ref(..)) || !plain(f, o) {
        return false;
    }
    let o = f.resolve(o);
    let Some(s) = o.as_stream() else { return false };
    // With a false length, some programs draw only a piece and others look for the end.
    if s.dict.get(b"Length").and_then(|l| f.resolve(l).as_i64()) != Some(s.raw.len() as i64) {
        return false;
    }
    // Three times as long at most: nothing is inflated for something else.
    if s.raw.len() > made.raw.len().saturating_mul(3).saturating_add(256) || !f.spend(made.raw.len()) {
        return false;
    }
    if !same_except(&s.dict, &made.dict, &[b"Length", b"Filter"], &[]) {
        return false;
    }
    if !matches!(s.dict.get(b"Filter"), None | Some(Obj::Name(_))) {
        return false;
    }
    let same = f.decode(s).is_some_and(|(b, codec)| matches!(codec, crate::filters::Codec::None) && b == made.raw);
    let font = made.dict.get(b"Resources").and_then(Obj::as_dict).and_then(|r| r.get(b"Font")).and_then(Obj::as_dict).and_then(|d| d.get(b"F0"));
    same && font.is_none_or(|o| honest(f, o))
}

/// A font every program has, that says nothing of its own about what its codes draw or measure.
fn honest(f: &File, o: &Obj) -> bool {
    if !plain(f, o) {
        return false;
    }
    let o = f.resolve(o);
    let Some(d) = o.as_dict() else { return false };
    let base = d.get(b"BaseFont").and_then(Obj::as_name);
    if !only(d, &[b"Type", b"Subtype", b"Name", b"BaseFont", b"Encoding"]) || d.get(b"Subtype").and_then(Obj::as_name) != Some(b"Type1") || !base.is_some_and(|b| LETTERS.contains(&b)) {
        return false;
    }
    let named = |o: Option<&Obj>| match o {
        None => true,
        Some(o) => matches!(o.as_name(), Some(b"WinAnsiEncoding" | b"MacRomanEncoding" | b"StandardEncoding")),
    };
    let Some(e) = d.get(b"Encoding") else { return true };
    if !plain(f, e) {
        return false;
    }
    let e = f.resolve(e);
    let Some(d) = e.as_dict() else { return named(Some(&e)) };
    if !only(d, &[b"Type", b"BaseEncoding", b"Differences"]) || !named(d.get(b"BaseEncoding")) {
        return false;
    }
    let Some(v) = d.get(b"Differences") else { return true };
    // Each code once.
    let mut next = 0;
    v.as_array().is_some_and(|a| a.len() <= 512 && a.iter().all(|x| match x {
        Obj::Int(n) if *n >= next => {
            next = *n;
            true
        }
        Obj::Name(_) => {
            next += 1;
            true
        }
        _ => false,
    }))
}

#[cfg(test)]
#[path = "agreed_tests.rs"]
mod tests;
