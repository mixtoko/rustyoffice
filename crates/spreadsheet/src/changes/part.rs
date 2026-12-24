//! The tracked changes in the file: a part of their own that other programs leave alone, with
//! what is needed to have them back as they were.
//!
//! Places go in short: `3` is the line there is now and `3@12` one that change 12 deleted; a cell is
//! `sheet.row.column`, and `sheet.row.column^7` one that move 7 covered. The numbers of formats are
//! always in the attributes `s` and `d`, for whoever has to give them others.
use ooxml::light_sort::LightSort as _;
use super::refs::{Piece, Ref, DEAD};
use super::*;
use crate::{MAX_COLS, MAX_ROWS};
use ooxml::tree::escape;
use ooxml::xml::{Ev, Reader};
use ooxml::Package;
use std::collections::HashSet;
use std::fmt::Write;

/// Pixels of a row or a column.
const MAX_SIZE: f32 = 10_000.;
const NS: &str = "urn:rustyoffice:changes";
const ITEM_ID: &str = "{B4C5D9A6-7E1D-4E0B-9C33-52A7F1E60D48}";
/// Where they come from an OpenDocument file, that has already looked whether they are of it.
pub(crate) const FROM_ODS: &str = "customXml/rustyoffice-track.xml";
/// The same as the standard says them, with the formulas in English.
pub(crate) const STANDARD: &str = "customXml/rustyoffice-changes.xml";
pub(crate) const FOREIGN: &str = "los cambios registrados no se han cargado: el archivo se ha modificado después con otro programa";
pub(super) const UNSURE: &str = "el archivo no dice de qué hoja son algunos cambios registrados: van con la hoja que se eliminó después";
pub(crate) const BROKEN: &str = "los cambios registrados no se han podido leer";
/// Why nothing was saved: see [`Editor::bytes_or_without`] and [`Editor::drop_changes`].
pub const UNREADABLE: &str = "el registro de cambios no se podría volver a leer, y no se ha guardado nada: puedes guardar el libro sin él";
/// What is said of a file that had to go without them.
pub const LEFT_OUT: &str = "el registro de cambios no se podría volver a leer: el archivo va sin él";
/// What reading a file says of them.
pub(crate) fn is_notice(w: &str) -> bool {
    [FOREIGN, UNSURE, BROKEN].contains(&w)
}

fn text(o: &mut String, name: &str, t: &str) {
    let _ = write!(o, "<{name}>{}</{name}>", escape(&ooxml::escape_x(t)).replace('\r', "&#13;"));
}
impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if self.gone == 0 { write!(f, "{}", self.n) } else { write!(f, "{}@{}", self.n, self.gone) }
    }
}
impl std::fmt::Display for Spot {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.sheet, self.row, self.col)?;
        if self.under == 0 { Ok(()) } else { write!(f, "^{}", self.under) }
    }
}
pub(super) fn spans(v: &[Span]) -> String {
    v.iter().map(|s| format!("{}+{}", s.line, s.n)).collect::<Vec<_>>().join(" ")
}
fn rect(r: &Rect) -> String {
    let blocked: Vec<String> = r.blocked.iter().map(|b| b.to_string()).collect();
    format!("{};{};{};{}", r.sheet, spans(&r.rows), spans(&r.cols), blocked.join(" "))
}
fn pair(p: Option<(Line, Line)>) -> String {
    p.map_or(String::new(), |(a, b)| format!("{a}:{b}"))
}
fn axis(a: Axis) -> char {
    match a {
        Axis::Rows => 'r',
        Axis::Columns => 'c',
        Axis::Sheets => 's',
    }
}
/// Its attributes, and what goes inside. `plain`: the colours of its letters do not depend on the
/// theme of the workbook.
fn was(w: &Was, texts: &crate::SharedStrings, plain: bool) -> (String, String) {
    let (mut a, mut o) = (String::new(), String::new());
    let mut value = |k: char, t: String| {
        let _ = write!(a, " y=\"{k}\"");
        text(&mut o, "v", &t);
    };
    match &w.value {
        Value::Empty => {}
        Value::Num(n) => value('n', n.to_string()),
        Value::Txt(t) => match w.shared.and_then(|d| texts.runs(d, t, plain)) {
            Some(runs) => {
                a.push_str(" y=\"t\"");
                o.push_str("<si>");
                crate::rich::write(&mut o, "", t, &runs, |t| escape(&ooxml::escape_x(t)).replace('\r', "&#13;"));
                o.push_str("</si>");
            }
            None => value('t', t.clone()),
        },
        Value::Log(b) => value('b', (*b as u8).to_string()),
        Value::Error(e) => value('e', crate::error_name(*e as usize).unwrap_or("#VALUE!").into()),
    }
    if w.style != 0 {
        let _ = write!(a, " s=\"{}\"", w.style);
    }
    let _ = match w.array {
        Fills::One => Ok(()),
        Fills::Dynamic => write!(a, " fill=\"d\""),
        Fills::Same => write!(a, " fill=\"o\""),
        Fills::Fixed(r, c) => write!(a, " fill=\"{r} {c}\""),
    };
    if let Some(f) = &w.formula {
        text(&mut o, "f", f);
    }
    (a, o)
}

impl Track {
    /// `sum`: what the rest of the file is, to know whether it is still the same.
    pub(crate) fn write(&self, sum: u64, l: &Workbook, plain: bool) -> String {
        let was = |w: &Was| was(w, &l.texts, plain);
        let mut o = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<track xmlns=\"{NS}\" v=\"1\" on=\"{}\" next=\"{}\" sum=\"{sum:016x}\"", self.recording as u8, self.next);
        let areas = self.write_areas(l);
        if !areas.is_empty() {
            let _ = write!(o, " areas=\"{}\"", escape(&areas));
        }
        o.push('>');
        self.names.iter().for_each(|n| text(&mut o, "sheet", n));
        // Not those with nothing left.
        let mut used = vec![u16::MAX; self.authors.len()];
        let mut n = 0;
        for c in &self.list {
            if let Some(u) = used.get_mut(c.author as usize).filter(|u| **u == u16::MAX) {
                *u = n;
                n += 1;
                text(&mut o, "author", &self.authors[c.author as usize]);
            }
        }
        if let Some(k) = &self.key {
            text(&mut o, "key", k);
        }
        for c in &self.list {
            let _ = write!(o, "<c i=\"{}\" a=\"{}\" t=\"{}\"", c.id, used.get(c.author as usize).copied().unwrap_or(0), escape(&c.date));
            let _ = match c.state {
                State::Pending => Ok(()),
                State::Accepted => write!(o, " st=\"a\""),
                State::Rejected => write!(o, " st=\"r\""),
            };
            if c.rejects != 0 {
                let _ = write!(o, " rejects=\"{}\"", c.rejects);
            }
            let mut inside = String::new();
            let _ = match &c.what {
                What::Cell { at, was: w, dress } => {
                    let (a, i) = was(w);
                    inside = i;
                    let _ = write!(o, " k=\"cell\" at=\"{at}\"{a}");
                    dress.map_or(Ok(()), |d| write!(o, " d=\"{d}\""))
                }
                What::Insert { axis: a, sheet, spans: v } => write!(o, " k=\"in\" x=\"{}\" h=\"{sheet}\" v=\"{}\"", axis(*a), spans(v)),
                What::Delete(d) => {
                    if let Some(n) = &d.name {
                        text(&mut inside, "name", n);
                    }
                    write!(o, " k=\"out\" x=\"{}\" h=\"{}\" at=\"{}\" tie=\"{}\" n=\"{}\"", axis(d.axis), d.sheet, d.at, d.tie, d.n)
                }
                What::Move(m) => write!(o, " k=\"move\" from=\"{}\" to=\"{}\"", rect(&m.from), rect(&m.to)),
                What::Rejection => write!(o, " k=\"no\""),
            };
            if let Some(n) = &c.note {
                text(&mut inside, "note", n);
            }
            let _ = if inside.is_empty() { write!(o, "/>") } else { write!(o, ">{inside}</c>") };
        }
        for g in self.ghosts.iter() {
            let (a, i) = was(&g.was);
            let _ = write!(o, "<g at=\"{}\"{a}>{i}</g>", g.at);
        }
        for x in self.looks.iter() {
            let _ = write!(o, "<l x=\"{}\" h=\"{}\" at=\"{}\"", axis(x.axis), x.sheet, x.line);
            if let Some(z) = x.size {
                let _ = write!(o, " z=\"{z}\"");
            }
            if let Some(z) = x.shown {
                let _ = write!(o, " shown=\"{z}\"");
            }
            if x.fixed {
                o.push_str(" fixed=\"1\"");
            }
            if let Some(s) = x.style {
                let _ = write!(o, " s=\"{s}\"");
            }
            o.push_str("/>");
        }
        for x in self.merged.iter() {
            let _ = write!(o, "<u r=\"{}\" under=\"{}\" alone=\"{}\"/>", rect(&x.rect), x.under, x.alone as u8);
        }
        for k in self.kept.iter() {
            let mut inside = String::new();
            let _ = match &k.home {
                Home::Cell(s) => write!(o, "<k at=\"{s}\">"),
                Home::Was(id) => write!(o, "<k was=\"{id}\">"),
                Home::Name(n, h) => {
                    text(&mut inside, "name", n);
                    write!(o, "<k h=\"{}\">", h.map_or(String::new(), |h| h.to_string()))
                }
            };
            text(&mut inside, "now", &k.now);
            for p in &k.pieces {
                match p {
                    Piece::Text(t) => text(&mut inside, "p", t),
                    Piece::Span(a, b, t) => {
                        let _ = write!(inside, "<z a=\"{a}\" b=\"{b}\">");
                        inside.push_str(&escape(&ooxml::escape_x(t)));
                        inside.push_str("</z>");
                    }
                    Piece::Ref(r) => {
                        let marks: String = r.marks.iter().chain([&r.two, &r.turned.0, &r.turned.1]).map(|b| if *b { '1' } else { '0' }).collect();
                        let stay: Vec<String> = r.stay.iter().map(|s| s.to_string()).collect();
                        let sheet = if r.sheet == DEAD { "x".into() } else { r.sheet.to_string() };
                        let _ = write!(inside, "<r h=\"{sheet}\" r=\"{}\" c=\"{}\" m=\"{marks}\" stay=\"{}\" named=\"{}\">", pair(r.rows), pair(r.cols), stay.join(" "), r.named.is_some() as u8);
                        inside.push_str(&escape(&ooxml::escape_x(r.named.as_deref().unwrap_or(""))));
                        inside.push_str("</r>");
                    }
                }
            }
            o.push_str(&inside);
            o.push_str("</k>");
        }
        o.push_str("</track>");
        o
    }
    /// What `write` wrote. `None` if anything in it is not as it writes it.
    pub(crate) fn read(b: &[u8], l: &mut Workbook) -> Option<Track> {
        let (mut fonts, mut rich) = (Default::default(), vec![]);
        let mut t = Self::read_with(b, l, &mut fonts, &mut rich)?;
        // Those with letters of several formats go with the texts of the workbook.
        let texts = Arc::make_mut(&mut l.texts);
        for (ghost, k, runs) in rich {
            let was = if ghost {
                &mut Arc::make_mut(&mut t.ghosts).get_mut(k)?.was
            } else {
                match &mut Arc::make_mut(t.list.get_mut(k)?).what {
                    What::Cell { was, .. } => was,
                    _ => return None,
                }
            };
            if let Value::Txt(x) = &was.value {
                was.shared = texts.add(x, runs);
            }
        }
        Some(t)
    }
    /// `rich`: whether it is of what was taken or of the changes, its place there and its letters.
    fn read_with(b: &[u8], l: &Workbook, fonts: &mut crate::rich::Fonts, rich: &mut Vec<(bool, usize, Vec<crate::rich::Run>)>) -> Option<Track> {
        let mut r = Reader::of(b).ok()?;
        while r.next().ok()? != Ev::Open {}
        if r.name() != b"track" || r.attr("v")? != "1" {
            return None;
        }
        let mut t = Track::new(l);
        t.recording = r.attr("on")? == "1";
        t.next = r.attr_num("next")?;
        let (mut names, mut authors, mut ghosts, mut looks, mut merged, mut kept) = (vec![], vec![], vec![], vec![], vec![], vec![]);
        // Everything counts, also the pieces of the places.
        let mut room = 2 * MAX_PIECES + MAX_CHANGES;
        if let Some(s) = r.attr("areas") {
            t.areas = Arc::new(Self::read_areas(&s, l, &mut room)?);
        }
        let mut texts = 0usize;
        loop {
            match r.next().ok()? {
                Ev::Close => break,
                Ev::Text => continue,
                Ev::End => return None,
                Ev::Open => {}
            }
            room = room.checked_sub(1)?;
            match r.name() {
                b"sheet" => names.push(string(&mut r, &mut texts)?),
                b"author" => authors.push(Arc::from(string(&mut r, &mut texts)?)),
                b"key" => t.key = Some(string(&mut r, &mut texts)?.into()),
                b"c" => {
                    let id = r.attr_num("i")?;
                    let author = r.attr_num("a")?;
                    let date: Arc<str> = (&*r.attr("t")?).into();
                    texts += date.len();
                    let state = match r.attr("st").as_deref() {
                        None => State::Pending,
                        Some("a") => State::Accepted,
                        Some("r") => State::Rejected,
                        _ => return None,
                    };
                    let rejects = r.attr_num("rejects").unwrap_or(0);
                    let mut what = match &*r.attr("k")? {
                        "cell" => What::Cell { at: to_spot(&r.attr("at")?)?, was: to_was(&r)?, dress: r.attr_num("d") },
                        "in" => What::Insert { axis: to_axis(&r.attr("x")?)?, sheet: to_line(&r.attr("h")?)?, spans: to_spans(&r.attr("v")?, &mut room)? },
                        "out" => What::Delete(Deletion { axis: to_axis(&r.attr("x")?)?, sheet: to_line(&r.attr("h")?)?, at: to_line(&r.attr("at")?)?, tie: r.attr_num("tie")?, n: r.attr_num("n")?, name: None }),
                        "move" => What::Move(Box::new(Moved { from: to_rect(&r.attr("from")?, &mut room)?, to: to_rect(&r.attr("to")?, &mut room)? })),
                        "no" => What::Rejection,
                        _ => return None,
                    };
                    let mut note = None;
                    let mut runs = None;
                    inside(&mut r, &mut texts, Some((l, fonts, &mut runs)), |name, t| {
                        match (name, &mut what) {
                            (b"note", _) => note = Some(t.into()),
                            (b"name", What::Delete(d)) => d.name = Some(t.into()),
                            (_, What::Cell { was, .. }) => fill(was, name, t)?,
                            _ => return None,
                        }
                        Some(())
                    })?;
                    if let What::Cell { was, .. } = &mut what {
                        settle(was);
                        rich.extend(runs.map(|v| (false, t.list.len(), v)));
                    }
                    t.list.push(Arc::new(Change { id, author, date, note, state, rejects, what }));
                }
                b"g" => {
                    let (at, mut was) = (to_spot(&r.attr("at")?)?, to_was(&r)?);
                    let mut runs = None;
                    inside(&mut r, &mut texts, Some((l, fonts, &mut runs)), |name, t| fill(&mut was, name, t))?;
                    settle(&mut was);
                    rich.extend(runs.map(|v| (true, ghosts.len(), v)));
                    ghosts.push(Ghost { at, was });
                }
                b"l" => {
                    let (size, shown) = (r.attr_num::<f32>("z"), r.attr_num::<f32>("shown"));
                    looks.push(Look { axis: to_axis(&r.attr("x")?)?, sheet: to_line(&r.attr("h")?)?, line: to_line(&r.attr("at")?)?, size, shown, fixed: r.attr("fixed").is_some(), style: r.attr_num("s") });
                    inside(&mut r, &mut texts, None, |_, _| None)?;
                }
                b"u" => {
                    merged.push(Union { rect: to_rect(&r.attr("r")?, &mut room)?, under: r.attr_num("under")?, alone: r.attr("alone")? == "1" });
                    inside(&mut r, &mut texts, None, |_, _| None)?;
                }
                b"k" => {
                    let mut home = match (r.attr("at"), r.attr_num("was"), r.attr("h")) {
                        (Some(s), ..) => Home::Cell(to_spot(&s)?),
                        (_, Some(id), _) => Home::Was(id),
                        (.., Some(h)) => Home::Name("".into(), if h.is_empty() { None } else { Some(to_line(&h)?) }),
                        _ => return None,
                    };
                    let (mut now, mut pieces) = (None, vec![]);
                    loop {
                        match r.next().ok()? {
                            Ev::Close => break,
                            Ev::Text => continue,
                            Ev::End => return None,
                            Ev::Open => {}
                        }
                        room = room.checked_sub(1)?;
                        match r.name() {
                            b"now" => now = Some(string(&mut r, &mut texts)?.into()),
                            b"name" => {
                                let Home::Name(n, _) = &mut home else { return None };
                                *n = string(&mut r, &mut texts)?.into();
                            }
                            b"p" => pieces.push(Piece::Text(string(&mut r, &mut texts)?.into())),
                            b"z" => {
                                let (a, b) = (to_line(&r.attr("a")?)?, to_line(&r.attr("b")?)?);
                                pieces.push(Piece::Span(a, b, string(&mut r, &mut texts)?.into()));
                            }
                            b"r" => {
                                let h = r.attr("h")?;
                                let sheet = if h == "x" { DEAD } else { to_line(&h)? };
                                let (rows, cols) = (to_pair(&r.attr("r")?)?, to_pair(&r.attr("c")?)?);
                                let m: Vec<bool> = r.attr("m")?.bytes().map(|b| b == b'1').collect();
                                let &[a, b, c, d, two, x, y] = &m[..] else { return None };
                                let stay = to_ids(&r.attr("stay")?, &mut room)?;
                                let named = r.attr("named")? == "1";
                                let name = string(&mut r, &mut texts)?;
                                pieces.push(Piece::Ref(Ref { sheet, rows, cols, stay, named: named.then(|| name.into()), two, marks: [a, b, c, d], turned: (x, y) }));
                            }
                            _ => return None,
                        }
                    }
                    kept.push(Kept { home, now: now?, pieces });
                }
                _ => return None,
            }
        }
        // Line breaks and tabs are not the same once read again, nor in an attribute as in a text.
        let seen = |n: &String| n.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>();
        if !names.iter().map(seen).eq(l.sheets.iter().map(|h| seen(&h.name))) {
            return None;
        }
        (t.authors, t.ghosts, t.looks, t.merged, t.kept) = (Arc::new(authors), Arc::new(ghosts), Arc::new(looks), Arc::new(merged), Arc::new(kept));
        t.weigh();
        t.right_formats(l);
        t.is_sound(l).then_some(t)
    }
    /// Every place is one that can be, and nothing goes round in circles.
    /// What does not pass is not read, and what is recorded always has to.
    pub(super) fn is_sound(&self, l: &Workbook) -> bool {
        self.flaw(l).is_none()
    }
    /// What there is in it that cannot be.
    pub(super) fn flaw(&self, l: &Workbook) -> Option<&'static str> {
        if self.items() > MAX_CHANGES || self.texts > MAX_TEXTS || self.filled > MAX_FILLED || self.pieces > MAX_PIECES || self.next > NEVER / 2 || self.authors.len() > MAX_AUTHORS || !self.list.is_sorted_by(|a, b| a.id < b.id) || self.list.first().is_some_and(|c| c.id == 0) || self.list.last().is_some_and(|c| c.id >= self.next) {
            return Some("counts");
        }
        let (mut gone, mut moves) = (HashMap::new(), HashSet::new());
        for c in &self.list {
            match &c.what {
                What::Delete(d) => drop(gone.insert(c.id, (d.axis, d.n, d.at, d.sheet))),
                What::Move(_) => drop(moves.insert(c.id)),
                _ => {}
            }
        }
        let limit = |axis: Axis| if axis == Axis::Sheets { l.sheets.len() as u32 } else { super::follow::limit(axis) };
        // `n` lines from `x`, that are all in the same place.
        let good = |axis: Axis, x: Line, n: u32| {
            let max = if x.gone == 0 { limit(axis) } else { gone.get(&x.gone).filter(|g| g.0 == axis).map_or(0, |g| g.1) };
            x.n <= max && n <= max - x.n
        };
        // The lines that a deletion took are of its sheet.
        let own = |sheet: Line, x: Line| x.gone == 0 || gone.get(&x.gone).is_some_and(|g| g.3 == sheet);
        // What was deleted can only be inside what was deleted later.
        let mut later: HashSet<u32> = HashSet::new();
        for c in self.list.iter().rev() {
            let What::Delete(d) = &c.what else { continue };
            let inside = |x: Line| x.gone == 0 || later.contains(&x.gone);
            // One sheet at a time, and nothing is inside it but its own rows and columns.
            let ends = if d.axis == Axis::Sheets { d.at.gone == 0 } else { good(Axis::Sheets, d.sheet, 1) && own(d.sheet, d.at) };
            if !inside(d.at) || !inside(d.sheet) || d.n == 0 || d.n > if d.axis == Axis::Sheets { 1 } else { limit(d.axis) } || !good(d.axis, d.at, 0) || !ends || d.tie as usize > MAX_CHANGES {
                return Some("deletions");
            }
            later.insert(c.id);
        }
        let spot = |s: &Spot| {
            if s.under != 0 {
                // From the first row and the first column of a move.
                return moves.contains(&s.under) && good(Axis::Sheets, s.sheet, 1) && s.row.gone == 0 && s.col.gone == 0 && s.row.n < MAX_ROWS && s.col.n < MAX_COLS;
            }
            good(Axis::Sheets, s.sheet, 1) && good(Axis::Rows, s.row, 1) && good(Axis::Columns, s.col, 1) && own(s.sheet, s.row) && own(s.sheet, s.col)
        };
        // Each line once.
        let apart = |v: &[Span]| {
            let mut v: Vec<(Line, u32)> = v.iter().map(|s| (s.line, s.n)).collect();
            v.light_sort();
            v.windows(2).all(|w| w[0].0.gone != w[1].0.gone || w[1].0.n - w[0].0.n >= w[0].1)
        };
        let some = |axis: Axis, v: &[Span]| !v.is_empty() && v.iter().all(|s| s.n > 0 && good(axis, s.line, s.n)) && (v.len() == 1 || apart(v));
        let rect = |r: &Rect| good(Axis::Sheets, r.sheet, 1) && some(Axis::Rows, &r.rows) && some(Axis::Columns, &r.cols) && r.rows.iter().chain(&r.cols).all(|s| own(r.sheet, s.line));
        let lines = |axis: Axis, sheet: Line, v: &[Span]| v.is_empty() || some(axis, v) && v.iter().all(|s| own(sheet, s.line));
        let areas = self.areas.iter().all(|a| {
            a.sheet.gone == 0 && good(Axis::Sheets, a.sheet, 1) && [&a.gone, &a.new].iter().all(|v| lines(Axis::Rows, a.sheet, &v[0]) && lines(Axis::Columns, a.sheet, &v[1])) && lines(Axis::Columns, a.sheet, &a.bare)
        });
        let fits = |w: &Was| match w.array {
            Fills::Fixed(r, c) => w.formula.is_some() && r > 0 && c > 0 && w.filled() <= MAX_ARRAY,
            Fills::Dynamic => w.formula.is_some(),
            Fills::Same => w.formula.is_none() && w.value == Value::Empty,
            Fills::One => true,
        } && !matches!(w.value, Value::Num(n) if !n.is_finite());
        let authors = self.authors.len();
        let list = self.list.iter().all(|c| {
            (c.author as usize) < authors
                && match &c.what {
                    What::Cell { at, was, .. } => spot(at) && fits(was) && was.array != Fills::Same,
                    What::Insert { axis, sheet, spans } => some(*axis, spans) && (*axis == Axis::Sheets || good(Axis::Sheets, *sheet, 1) && spans.iter().all(|s| own(*sheet, s.line))),
                    What::Move(m) => rect(&m.from) && rect(&m.to),
                    What::Delete(_) | What::Rejection => true,
                }
        });
        let mut there = HashSet::new();
        // Kept only for what is not in the sheets: with one of a cell that is, there would be two.
        let away = |s: &Spot| s.under != 0 || [s.sheet, s.row, s.col].iter().any(|x| x.gone != 0);
        let ghosts = self.ghosts.iter().all(|g| away(&g.at) && spot(&g.at) && fits(&g.was) && there.insert(g.at));
        let looks = self.looks.iter().all(|x| (x.line.gone != 0 || x.sheet.gone != 0) && x.axis != Axis::Sheets && own(x.sheet, x.line) && good(Axis::Sheets, x.sheet, 1) && good(x.axis, x.line, 1));
        let merged = self.merged.iter().all(|u| rect(&u.rect) && (u.under == 0 || moves.contains(&u.under)));
        let side = |axis: Axis, p: Option<(Line, Line)>| p.is_none_or(|(a, b)| good(axis, a, 1) && good(axis, b, 1) && (a.gone != b.gone || a.n <= b.n));
        let kept = self.kept.iter().all(|k| {
            let home = match &k.home {
                Home::Cell(s) => spot(s),
                Home::Was(id) => *id != 0,
                Home::Name(_, h) => h.is_none_or(|h| good(Axis::Sheets, h, 1)),
            };
            home && k.pieces.iter().all(|p| match p {
                Piece::Text(_) => true,
                Piece::Span(a, b, _) => good(Axis::Sheets, *a, 1) && good(Axis::Sheets, *b, 1),
                Piece::Ref(r) => (r.sheet == DEAD || good(Axis::Sheets, r.sheet, 1)) && side(Axis::Rows, r.rows) && side(Axis::Columns, r.cols),
            })
        });
        let sizes = self.looks.iter().flat_map(|x| x.size.into_iter().chain(x.shown)).all(|z| (0. ..=MAX_SIZE).contains(&z));
        [(list, "changes"), (ghosts, "cells"), (looks, "lines"), (merged, "merged"), (kept, "formulas"), (sizes, "sizes"), (areas, "areas")].iter().find(|x| !x.0).map(|x| x.1)
    }
    /// A format that is not there is none.
    fn right_formats(&mut self, l: &Workbook) {
        let styles = l.styles.count();
        let wrong = |s: u16| s as usize >= styles;
        for c in &mut self.list {
            if matches!(&c.what, What::Cell { was, dress, .. } if wrong(was.style) || dress.is_some_and(wrong)) {
                if let What::Cell { was, dress, .. } = &mut Arc::make_mut(c).what {
                    was.style = if wrong(was.style) { 0 } else { was.style };
                    *dress = dress.filter(|d| !wrong(*d));
                }
            }
        }
        if self.ghosts.iter().any(|g| wrong(g.was.style)) {
            Arc::make_mut(&mut self.ghosts).iter_mut().filter(|g| wrong(g.was.style)).for_each(|g| g.was.style = 0);
        }
        if self.looks.iter().any(|x| x.style.is_some_and(wrong)) {
            Arc::make_mut(&mut self.looks).iter_mut().filter(|x| x.style.is_some_and(wrong)).for_each(|x| x.style = None);
        }
    }
}
fn string(r: &mut Reader, texts: &mut usize) -> Option<String> {
    let mut t = r.text_until_end().ok()?;
    ooxml::unescape(&mut t);
    *texts += t.len();
    (*texts <= 4 * MAX_TEXTS).then_some(t)
}
type Letters<'a> = (&'a Workbook, &'a mut crate::rich::Fonts, &'a mut Option<Vec<crate::rich::Run>>);
/// Its children, which only have text; but for the text of a cell, that may say its letters.
fn inside(r: &mut Reader, texts: &mut usize, mut letters: Option<Letters>, mut f: impl FnMut(&[u8], String) -> Option<()>) -> Option<()> {
    loop {
        match r.next().ok()? {
            Ev::Close => return Some(()),
            Ev::Open => {
                let name = r.name().to_vec();
                if let (b"si", Some((l, fonts, runs))) = (&name[..], &mut letters) {
                    let (t, v) = crate::reader::read_si(r, &l.styles, fonts).ok()?;
                    *texts += t.len();
                    if *texts > 4 * MAX_TEXTS || runs.is_some() {
                        return None;
                    }
                    // Without any it is a text like the others: those with nothing in them are not written.
                    **runs = Some(v).filter(|v| !v.is_empty());
                    f(b"v", t)?;
                    continue;
                }
                let t = string(r, texts)?;
                f(&name, t)?;
            }
            Ev::Text => {}
            Ev::End => return None,
        }
    }
}
pub(super) fn to_line(s: &str) -> Option<Line> {
    Some(match s.split_once('@') {
        None => Line::at(s.parse().ok()?),
        Some((n, g)) => Line { gone: g.parse().ok().filter(|g| *g != 0)?, n: n.parse().ok()? },
    })
}
fn to_spot(s: &str) -> Option<Spot> {
    let (s, under) = s.split_once('^').map_or(Some((s, 0)), |(s, u)| Some((s, u.parse().ok()?)))?;
    let mut v = s.split('.').map(to_line);
    let at = Spot { sheet: v.next()??, row: v.next()??, col: v.next()??, under };
    v.next().is_none().then_some(at)
}
pub(super) fn to_spans(s: &str, room: &mut usize) -> Option<Vec<Span>> {
    s.split(' ').filter(|x| !x.is_empty()).map(|x| {
        *room = room.checked_sub(1)?;
        let (a, n) = x.split_once('+')?;
        Some(Span { line: to_line(a)?, n: n.parse().ok()? })
    }).collect()
}
fn to_ids(s: &str, room: &mut usize) -> Option<Vec<u32>> {
    s.split(' ').filter(|x| !x.is_empty()).map(|x| {
        *room = room.checked_sub(1)?;
        x.parse().ok()
    }).collect()
}
fn to_rect(s: &str, room: &mut usize) -> Option<Rect> {
    let mut v = s.split(';');
    let r = Rect { sheet: to_line(v.next()?)?, rows: to_spans(v.next()?, room)?, cols: to_spans(v.next()?, room)?, blocked: to_ids(v.next()?, room)? };
    v.next().is_none().then_some(r)
}
fn to_pair(s: &str) -> Option<Option<(Line, Line)>> {
    if s.is_empty() {
        return Some(None);
    }
    let (a, b) = s.split_once(':')?;
    Some(Some((to_line(a)?, to_line(b)?)))
}
fn to_axis(s: &str) -> Option<Axis> {
    Some(match s {
        "r" => Axis::Rows,
        "c" => Axis::Columns,
        "s" => Axis::Sheets,
        _ => return None,
    })
}
/// What the attributes say; the texts come later.
fn to_was(r: &Reader) -> Option<Was> {
    let value = match r.attr("y").as_deref() {
        None => Value::Empty,
        Some("n") => Value::Num(0.),
        Some("t") => Value::Txt(String::new()),
        Some("b") => Value::Log(false),
        Some("e") => Value::Error(0),
        _ => return None,
    };
    let array = match r.attr("fill").as_deref() {
        None => Fills::One,
        Some("d") => Fills::Dynamic,
        Some("o") => Fills::Same,
        Some(s) => {
            let (a, b) = s.split_once(' ')?;
            Fills::Fixed(a.parse().ok()?, b.parse().ok()?)
        }
    };
    Some(Was { value, shared: None, formula: None, array, style: r.attr_num("s").unwrap_or(0) })
}
/// The one of an array that does not fit is only a result: a file cannot have it without the formula.
fn settle(w: &mut Was) {
    if w.formula.is_none() && matches!(w.value, Value::Error(crate::eval::SPILL)) {
        w.value = Value::Error(2);
    }
}
fn fill(w: &mut Was, name: &[u8], t: String) -> Option<()> {
    match (name, &mut w.value) {
        (b"f", _) => w.formula = Some(t.into()),
        (b"v", Value::Num(n)) => *n = t.parse().ok()?,
        (b"v", Value::Txt(x)) => *x = t,
        (b"v", Value::Log(b)) => *b = t == "1",
        (b"v", Value::Error(e)) => *e = t.parse().ok().filter(|e| (*e as usize) < crate::ERRORS.len()).unwrap_or_else(|| crate::error_code(&t)),
        _ => return None,
    }
    Some(())
}

/// The part that says that `item` is ours.
fn properties() -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<ds:datastoreItem ds:itemID=\"{ITEM_ID}\" xmlns:ds=\"http://schemas.openxmlformats.org/officeDocument/2006/customXml\"><ds:schemaRefs><ds:schemaRef ds:uri=\"{NS}\"/></ds:schemaRefs></ds:datastoreItem>")
}
/// Where they are in a file, if it has them.
fn find(q: &mut Package, workbook: &str) -> Option<String> {
    if !q.names().any(|n| n.to_ascii_lowercase().starts_with("customxml/")) {
        return None;
    }
    // Each part once, however many times it is named.
    let items: std::collections::BTreeSet<String> = q.relationships(workbook).into_values().filter(|r| r.kind == "customXml" && !r.external).map(|r| r.target).collect();
    items.into_iter().find(|p| {
        let head = q.head(p, 400).unwrap_or_default();
        memchr::memmem::find(&head, NS.as_bytes()).is_some()
    })
}
/// What the sheets, their formats and their texts are now, without reading them, and which date is
/// the first one.
fn sum(q: &mut Package, workbook: &str, sheets: &[String], l: &Workbook) -> u64 {
    let rels = q.relationships(workbook);
    let others = ["styles", "sharedStrings"].iter().filter_map(|k| rels.values().find(|r| r.kind == *k)).map(|r| r.target.clone()).collect::<Vec<_>>();
    sheets.iter().chain(&others).fold(0xCBF2_9CE4_8422_2325 ^ l.f1904 as u64, |h: u64, p| (h ^ q.fingerprint(p).unwrap_or(1)).wrapping_mul(0x0100_0000_01B3).rotate_left(23))
}
/// Takes them out of the file.
pub(crate) fn remove(q: &mut Package, workbook: &str) {
    let Some(item) = find(q, workbook) else { return };
    let props: Vec<String> = q.relationships(&item).into_values().filter(|r| !r.external).map(|r| r.target).collect();
    let same = |a: &str, b: &str| a.trim_start_matches('/').eq_ignore_ascii_case(b.trim_start_matches('/'));
    let mine: Vec<String> = q.relationships(workbook).into_iter().filter(|(_, r)| !r.external && same(&r.target, &item)).map(|(id, _)| id).collect();
    let _ = ooxml::parts::edit(q, &ooxml::parts::rels_path(workbook), |a| {
        a.root.children.retain(|c| !matches!(c, ooxml::tree::Child::E(e) if e.attr("Id").is_some_and(|id| mine.contains(&id))));
        Ok(())
    });
    let _ = ooxml::parts::edit(q, "[Content_Types].xml", |a| {
        a.root.children.retain(|c| !matches!(c, ooxml::tree::Child::E(e) if e.attr("PartName").is_some_and(|n| same(&n, &item) || props.iter().any(|p| same(p, &n)))));
        Ok(())
    });
    q.delete(&ooxml::parts::rels_path(&item));
    props.iter().chain([&item]).for_each(|p| q.delete(p));
}
/// Puts them in the file, whose other parts have to be already as they will be.
fn put(q: &mut Package, workbook: &str, sheets: &[String], t: &Track, l: &Workbook) -> Result<(), ooxml::Error> {
    let xml = t.write(sum(q, workbook, sheets, l), l, false).into_bytes();
    if let Some(item) = find(q, workbook) {
        q.set(&item, xml);
        return Ok(());
    }
    let n = (1..).find(|n| !q.exists(&format!("customXml/item{n}.xml")) && !q.exists(&format!("customXml/itemProps{n}.xml"))).unwrap_or(1);
    let (item, props) = (format!("customXml/item{n}.xml"), format!("customXml/itemProps{n}.xml"));
    ooxml::parts::add_part(q, workbook, &item, xml, "customXml", "application/xml")?;
    ooxml::parts::add_part(q, &item, &props, properties().into_bytes(), "customXmlProps", ooxml::bibliography::PROPERTIES_TYPE)?;
    Ok(())
}
/// The ones a file has, if they are still of it.
pub(crate) fn load(q: &mut Package, l: &mut Workbook) {
    if q.exists(FROM_ODS) {
        if let Some(mut t) = q.part(FROM_ODS).ok().and_then(|b| Track::read(&b, l)) {
            t.formulas_of(l, false);
            l.changes = Some(Arc::new(t));
            return;
        }
        if !q.exists(STANDARD) {
            l.warnings.push(BROKEN.into());
        }
    }
    if q.exists(STANDARD) {
        match q.part(STANDARD).map_err(|_| BROKEN.into()).and_then(|b| super::standard::read(&b, l)) {
            Ok((t, unsure)) => {
                l.changes = Some(Arc::new(t));
                if unsure {
                    l.warnings.push(UNSURE.into());
                }
            }
            Err(e) => l.warnings.push(e),
        }
        return;
    }
    let Some((workbook, item)) = q.primary().ok().and_then(|w| find(q, &w).map(|i| (w, i))) else { return };
    let Ok(sheets) = crate::reader::parts(q, &workbook) else { return };
    let now = format!(" sum=\"{:016x}\"", sum(q, &workbook, &sheets, l));
    if memchr::memmem::find(&q.head(&item, 400).unwrap_or_default(), now.as_bytes()).is_none() {
        l.warnings.push(FOREIGN.into());
        return;
    }
    match q.part(&item).ok().and_then(|b| Track::read(&b, l)) {
        Some(t) => l.changes = Some(Arc::new(t)),
        None => l.warnings.push(BROKEN.into()),
    }
}
/// The file as it will be, with those of `l` and no others.
pub(crate) fn save(q: &mut Package, workbook: &str, sheets: &[String], l: &Workbook) -> Result<(), ooxml::Error> {
    for p in [FROM_ODS, STANDARD] {
        if q.exists(p) {
            q.delete(p);
        }
    }
    match &l.changes {
        Some(t) if !t.is_idle() => put(q, workbook, sheets, t, l),
        _ => {
            remove(q, workbook);
            Ok(())
        }
    }
}
/// Whether a file has any, to read it or not.
pub(crate) fn any(q: &mut Package) -> bool {
    q.primary().is_ok_and(|w| find(q, &w).is_some())
}
impl Track {
    /// The formulas that lost something are written there in another way: `now` is the one there is.
    /// With `only`, those that somebody has changed since then are no longer kept.
    fn formulas_of(&mut self, l: &Workbook, only: bool) {
        if self.kept.is_empty() {
            return;
        }
        Arc::make_mut(&mut self.kept).retain_mut(|k| {
            let is = match &k.home {
                Home::Cell(s) => match s.now() {
                    Some((i, f, c)) => l.sheets.get(i).and_then(|h| h.formula(f, c)),
                    None => return true,
                },
                Home::Name(n, None) => l.names.iter().find(|x| x.name == **n && x.sheet.is_none()).map(|x| x.formula.clone()),
                Home::Name(n, Some(h)) if h.gone == 0 => l.names.iter().find(|x| x.name == **n && x.sheet == Some(h.n as usize)).map(|x| x.formula.clone()),
                _ => return true,
            };
            let Some(is) = is else { return false };
            if only {
                return *k.now == *is;
            }
            k.now = is.into();
            true
        });
        self.tidy();
    }
}
/// Before anything in the workbook is written in another way.
pub(crate) fn before_ods(l: &mut Workbook) {
    if let Some(mut t) = l.changes.take() {
        Arc::make_mut(&mut t).formulas_of(l, true);
        l.changes = Some(t);
    }
}
/// Leaves in a file on its way to OpenDocument those of `l`, as `odf::sheets` wants them.
pub(crate) fn for_ods(q: &mut Package, l: &Workbook) {
    let Some(t) = l.changes.as_ref().filter(|t| !t.is_idle()) else { return };
    q.set(FROM_ODS, t.write(0, l, true).into_bytes());
    q.set(STANDARD, super::standard::write(t, l).unwrap_or_default().into_bytes());
}
