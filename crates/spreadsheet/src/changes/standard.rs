//! The changes as an OpenDocument file has them (`table:tracked-changes`), for other programs to
//! see and decide those made here, and for theirs to be seen here.
//!
//! The formulas go in English in both ways: `odf::sheets` translates them. There all the places are
//! those of now: what is in deleted lines is where those lines were, and goes inside the deletion.
//! A deletion of several lines is one for each line, and each one names the one before it.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::areas::{inside, intersect};
use crate::edit::R;
use ooxml::xml::{Ev, Node, Reader};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

/// Deleted lines that are written: each one is an element.
const MAX_LINES: u64 = 200_000;
/// Pairs of moves and changes that are looked at to say which depend on which.
const MAX_PAIRS: usize = 20_000_000;
/// Names of changes that others need, in all.
const MAX_NEEDS: usize = 2_000_000;
/// Steps to put in order the deletions of a same place.
const MAX_STEPS: usize = 50_000_000;

fn escape(t: &str) -> String {
    let t: String = t.chars().filter(|c| !matches!(c, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}')).collect();
    ooxml::tree::escape(&t).replace('\n', "&#10;").replace('\t', "&#9;").replace('\r', "&#13;")
}
fn paragraphs(o: &mut String, t: &str) {
    for line in t.split('\n') {
        paragraph(o, line);
    }
}
fn paragraph(o: &mut String, line: &str) {
    o.push_str("<text:p>");
    let mut before = ' ';
    let mut spaces = 0;
    let end = |o: &mut String, n: &mut u32| {
        // LibreOffice does not look here at how many there are.
        if *n <= 8 {
            o.push_str(&"<text:s/>".repeat(*n as usize));
        } else {
            let _ = write!(o, "<text:s text:c=\"{n}\"/>");
        }
        *n = 0;
    };
    for c in line.chars() {
        if c == ' ' && before == ' ' {
            spaces += 1;
            continue;
        }
        end(o, &mut spaces);
        match c {
            '\t' => o.push_str("<text:tab/>"),
            _ => o.push_str(&escape(c.encode_utf8(&mut [0; 4]))),
        }
        before = c;
    }
    end(o, &mut spaces);
    o.push_str("</text:p>");
}
/// What a cell had. `at`: the sheet, the row and the column its formula is in.
fn cell(o: &mut String, w: &Was, at: (u32, u32, u32)) {
    o.push_str("<table:change-track-table-cell");
    if let Some(f) = &w.formula {
        // `odf` gives both what they are there.
        let _ = write!(o, " table:cell-address=\"{}.{}.{}\" table:formula=\"{}\"", at.0, at.1, at.2, escape(f));
        if let Fills::Fixed(r, c) = w.array {
            let _ = write!(o, " table:number-matrix-columns-spanned=\"{c}\" table:number-matrix-rows-spanned=\"{r}\"");
        }
    }
    let text = match &w.value {
        Value::Empty => None,
        Value::Num(n) => {
            let _ = write!(o, " office:value-type=\"float\" office:value=\"{n}\"");
            None
        }
        Value::Log(b) => {
            let _ = write!(o, " office:value-type=\"float\" office:value=\"{}\"", *b as u8);
            None
        }
        Value::Txt(t) => Some(t.clone()),
        Value::Error(e) => Some(crate::error_name(*e as usize).unwrap_or("#VALUE!").to_string()),
    };
    match text {
        Some(t) => {
            o.push_str(" office:value-type=\"string\">");
            // LibreOffice forgets the formula if its result needs more than letters, and it is computed again anyway.
            if w.formula.is_some() { paragraph(o, &t.split_whitespace().collect::<Vec<_>>().join(" ")) } else { paragraphs(o, &t) }
            o.push_str("</table:change-track-table-cell>");
        }
        None => o.push_str("/>"),
    }
}
fn kind(a: Axis) -> &'static str {
    match a {
        Axis::Rows => "row",
        Axis::Columns => "column",
        Axis::Sheets => "table",
    }
}

struct Writer<'a> {
    t: &'a Track,
    sheets: u32,
    gone: HashMap<u32, &'a Deletion>,
    tops: super::refs::Tops,
    /// The first number of each change there: a deletion has one for each line.
    ids: HashMap<u32, u32>,
    /// First and last of the lines of an insertion that go together, where there is more than one
    /// group: something was accepted among them. Each one is another insertion there.
    groups: HashMap<u32, Vec<(u32, u32)>>,
}
impl Writer<'_> {
    /// Where a line is, or was if it is no longer there.
    fn now(&self, x: Line) -> u32 {
        self.tops.get(&x.gone).filter(|_| x.gone != 0).copied().unwrap_or(x.n)
    }
    fn sheet(&self, x: Line) -> u32 {
        self.now(x).min(self.sheets.saturating_sub(1))
    }
    fn spot(&self, s: &Spot) -> (u32, u32, u32) {
        let base = if s.under == 0 { None } else { self.t.get(s.under) };
        if let Some(What::Move(m)) = base.map(|c| &c.what) {
            let r = self.range(&m.to);
            return (r.0, r.1 + s.row.n, r.2 + s.col.n);
        }
        (self.sheet(s.sheet), self.now(s.row), self.now(s.col))
    }
    /// Sheet, first row, first column, last row and last column.
    fn range(&self, r: &Rect) -> (u32, u32, u32, u32, u32) {
        let side = |v: &[Span]| ends(v).unwrap_or_else(|| {
            let n = v.first().map_or(0, |s| self.now(s.line));
            (n, n)
        });
        let (rows, cols) = (side(&r.rows), side(&r.cols));
        (self.sheet(r.sheet), rows.0, cols.0, rows.1, cols.1)
    }
    fn id(&self, id: u32, line: u32) -> String {
        format!("ct{}", self.ids.get(&id).map_or(0, |k| k + line))
    }
    /// The number of the insertion that has a line.
    fn group(&self, id: u32, x: Line) -> String {
        let k = self.groups.get(&id).filter(|_| x.gone == 0).map_or(0, |v| v.partition_point(|g| g.0 <= x.n).saturating_sub(1));
        self.id(id, k as u32)
    }
    /// The number of its last line.
    fn last(&self, id: u32) -> String {
        self.id(id, self.gone.get(&id).map_or(0, |d| d.n - 1))
    }
}

/// The inserted lines, to know which insertion one is of.
struct Inserted(Vec<((Axis, Line, u32), u32, u32, u32)>);
impl Inserted {
    fn of(t: &Track) -> Inserted {
        let mut v = vec![];
        for c in &t.list {
            if let What::Insert { axis, sheet, spans } = &c.what {
                v.extend(spans.iter().map(|s| (Self::space(*axis, *sheet, s.line), s.line.n, s.n, c.id)));
            }
        }
        v.light_sort_by_key(|x| (x.0 .0 as u8, x.0 .1, x.0 .2, x.1));
        Inserted(v)
    }
    /// The lines of now go by sheets, and the deleted ones by their deletion.
    fn space(axis: Axis, sheet: Line, x: Line) -> (Axis, Line, u32) {
        (axis, if x.gone != 0 || axis == Axis::Sheets { Line::default() } else { sheet }, x.gone)
    }
    fn at(&self, axis: Axis, sheet: Line, x: Line) -> Option<u32> {
        self.span(axis, sheet, x).map(|s| s.3)
    }
    fn span(&self, axis: Axis, sheet: Line, x: Line) -> Option<&((Axis, Line, u32), u32, u32, u32)> {
        let s = Self::space(axis, sheet, x);
        let k = self.0.partition_point(|y| (y.0 .0 as u8, y.0 .1, y.0 .2, y.1) <= (s.0 as u8, s.1, s.2, x.n));
        let y = self.0.get(k.checked_sub(1)?)?;
        (y.0 == s && x.n - y.1 < y.2).then_some(y)
    }
}

/// The lines of an insertion there are now, together with those inserted later among them.
fn groups(id: u32, axis: Axis, sheet: Line, spans: &[Span], inserted: &Inserted, among: &mut HashMap<u32, Vec<(u32, u32)>>, room: &mut usize) -> Option<Vec<(u32, u32)>> {
    let mut v: Vec<(u32, u32)> = spans.iter().filter(|s| s.line.gone == 0).map(|s| (s.line.n, s.line.n + s.n - 1)).collect();
    v.light_sort();
    let mut o: Vec<(u32, u32)> = vec![];
    for x in v {
        let Some(last) = o.last_mut() else {
            o.push(x);
            continue;
        };
        let mut p = last.1 + 1;
        let mut those = vec![];
        while p < x.0 {
            match inserted.span(axis, sheet, Line::at(p)).filter(|s| s.3 > id) {
                Some(s) => {
                    *room = room.checked_sub(1)?;
                    those.push((s.3, s.1));
                    p = s.1 + s.2;
                }
                None => break,
            }
        }
        if p >= x.0 {
            among.entry(id).or_default().extend(those);
            last.1 = x.1;
        } else {
            o.push(x);
        }
    }
    Some(o)
}
/// `None` if they are too many for other programs.
pub(crate) fn write(t: &Track, l: &Workbook) -> Option<String> {
    let mut w = Writer { t, sheets: l.sheets.len() as u32, gone: HashMap::new(), tops: t.tops(), ids: HashMap::new(), groups: HashMap::new() };
    let inserted = Inserted::of(t);
    // Those inserted later among the lines of an insertion, and one of their lines.
    let mut among: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
    let (mut next, mut lines) = (1u32, 0u64);
    let mut room = MAX_NEEDS;
    for c in &t.list {
        w.ids.insert(c.id, next);
        next += match &c.what {
            What::Delete(d) => {
                w.gone.insert(c.id, d);
                lines += d.n as u64;
                d.n
            }
            What::Insert { axis, sheet, spans } if spans.len() > 1 => {
                let v = groups(c.id, *axis, *sheet, spans, &inserted, &mut among, &mut room)?;
                let n = v.len().max(1) as u32;
                if n > 1 {
                    w.groups.insert(c.id, v);
                }
                n
            }
            _ => 1,
        };
        // Each deleted line of an insertion is looked at on its own.
        if let What::Insert { spans, .. } = &c.what {
            lines += spans.iter().filter(|s| s.line.gone != 0).map(|s| s.n as u64).sum::<u64>();
        }
        if lines > MAX_LINES {
            return None;
        }
    }
    // What goes inside each deleted line, and what each move covered.
    let mut inside: BTreeMap<(u32, u32), String> = BTreeMap::new();
    let mut cuts: BTreeMap<(u32, u32), String> = BTreeMap::new();
    let mut covered: HashMap<u32, String> = HashMap::new();
    let mut last: HashMap<Spot, u32> = HashMap::new();
    let mut previous: HashMap<u32, u32> = HashMap::new();
    for c in t.list.iter().filter(|c| matches!(c.what, What::Cell { .. })) {
        if let What::Cell { at, .. } = &c.what {
            if let Some(p) = last.insert(*at, c.id) {
                previous.insert(c.id, p);
            }
        }
    }
    let empty = Was::empty();
    let ghosts: HashMap<Spot, &Was> = t.ghosts.iter().map(|g| (g.at, &g.was)).collect();
    let bare = last.keys().filter(|s| s.now().is_none() && !ghosts.contains_key(s)).map(|s| (*s, &empty));
    let mut taken: Vec<(Spot, &Was)> = ghosts.iter().map(|(s, w)| (*s, *w)).chain(bare).collect();
    // Those of two deletions first: that is how they are told from the others (see `of_two`).
    taken.light_sort_by_key(|(s, _)| (s.row.gone == 0 || s.col.gone == 0, s.sheet, s.row, s.col, s.under));
    for (s, was) in taken {
        let id = last.get(&s);
        if id.is_none() && was.is_empty() {
            continue;
        }
        let at = w.spot(&s);
        let mut x = String::from("<table:cell-content-deletion");
        match id {
            Some(id) => {
                let _ = write!(x, " table:id=\"{}\">", w.id(*id, 0));
            }
            None => {
                let _ = write!(x, "><table:cell-address table:column=\"{}\" table:row=\"{}\" table:table=\"{}\"/>", at.2, at.1, at.0);
            }
        }
        cell(&mut x, was, at);
        x.push_str("</table:cell-content-deletion>");
        if s.under != 0 {
            covered.entry(s.under).or_default().push_str(&x);
            continue;
        }
        let mut of: Vec<Line> = [s.sheet, s.row, s.col].into_iter().filter(|x| x.gone != 0).collect();
        of.light_sort();
        // Of a deleted sheet, which rows it took says it already.
        if id.is_none() && of.len() > 1 {
            of.retain(|x| *x != s.sheet);
        }
        for x0 in of {
            inside.entry((x0.gone, x0.n)).or_default().push_str(&x);
        }
    }
    let mut seats: HashMap<(Axis, Line, Line), Vec<(u32, u32)>> = HashMap::new();
    for c in &t.list {
        // What was in a deleted sheet.
        let of = match &c.what {
            What::Insert { axis, sheet, .. } if *axis != Axis::Sheets => *sheet,
            What::Delete(d) if d.axis != Axis::Sheets => d.sheet,
            What::Move(m) if m.from.now().is_none() => m.from.sheet,
            What::Move(m) if m.to.now().is_none() => m.to.sheet,
            _ => Line::default(),
        };
        if of.gone != 0 {
            let n = w.groups.get(&c.id).map_or(1, |g| g.len() as u32).max(w.gone.get(&c.id).map_or(1, |d| d.n));
            for k in (0..n).filter(|k| !matches!(c.what, What::Delete(_)) || *k == n - 1) {
                let _ = write!(inside.entry((of.gone, of.n)).or_default(), "<table:change-deletion table:id=\"{}\"/>", w.id(c.id, k));
            }
        }
        match &c.what {
            What::Insert { spans, .. } => {
                let all = spans.iter().all(|s| s.line.gone != 0);
                let latest = spans.iter().filter(|s| s.line.gone != 0).map(|s| (s.line.gone, s.line.n + s.n - 1)).max();
                // In the order they were deleted: LibreOffice says whether each one was the first (1) or
                // the last (-1) of those that were left, and nothing of those in the middle.
                let lines: Vec<Line> = spans.iter().flat_map(|s| (0..if s.line.gone != 0 { s.n } else { 1 }).map(|k| Line { gone: s.line.gone, n: s.line.n + k })).collect();
                let mut order: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].gone != 0).collect();
                order.light_sort_by_key(|i| lines[*i]);
                let mut taken = vec![false; lines.len()];
                let (mut first, mut last) = (0, lines.len().saturating_sub(1));
                for i in order {
                    let x = lines[i];
                    if all && latest == Some((x.gone, x.n)) {
                        let _ = write!(inside.entry((x.gone, x.n)).or_default(), "<table:change-deletion table:id=\"{}\"/>", w.id(c.id, 0));
                    } else if i == first || i == last {
                        let _ = write!(cuts.entry((x.gone, x.n)).or_default(), "<table:insertion-cut-off table:id=\"{}\" table:position=\"{}\"/>", w.id(c.id, 0), if i == first { 1 } else { -1 });
                    }
                    taken[i] = true;
                    while first < last && taken[first] {
                        first += 1;
                    }
                    while last > first && taken[last] {
                        last -= 1;
                    }
                }
            }
            What::Delete(d) => {
                if d.at.gone != 0 {
                    let _ = write!(inside.entry((d.at.gone, d.at.n)).or_default(), "<table:change-deletion table:id=\"{}\"/>", w.last(c.id));
                }
                seats.entry((d.axis, if d.axis == Axis::Sheets { Line::default() } else { d.sheet }, d.at)).or_default().push((d.tie, c.id));
            }
            _ => {}
        }
    }
    // Lines deleted right after others already deleted name them.
    for (_, mut v) in seats {
        v.light_sort();
        let mut earlier: Vec<u32> = vec![];
        for (_, id) in v {
            while earlier.last().is_some_and(|x| *x > id) {
                earlier.pop();
            }
            if let Some(x) = earlier.last() {
                let _ = write!(inside.entry((id, 0)).or_default(), "<table:change-deletion table:id=\"{}\"/>", w.last(*x));
            }
            earlier.push(id);
        }
    }
    let mut needs: HashMap<String, Vec<String>> = HashMap::new();
    for c in &t.list {
        let mut on = |x: Option<u32>, n: Line, id: String| if let Some(x) = x.filter(|x| *x < c.id) { needs.entry(w.group(x, n)).or_default().push(id) };
        match &c.what {
            What::Cell { at, .. } if at.under == 0 => {
                on(inserted.at(Axis::Rows, at.sheet, at.row), at.row, w.id(c.id, 0));
                on(inserted.at(Axis::Columns, at.sheet, at.col), at.col, w.id(c.id, 0));
            }
            What::Insert { .. } => {
                for (id, n) in among.remove(&c.id).unwrap_or_default() {
                    needs.entry(w.group(c.id, Line::at(n))).or_default().push(w.group(id, Line::at(n)));
                }
            }
            What::Delete(d) if d.axis != Axis::Sheets => {
                for k in 0..d.n {
                    on(inserted.at(d.axis, d.sheet, Line { gone: c.id, n: k }), Line { gone: c.id, n: k }, w.id(c.id, k));
                }
            }
            _ => {}
        }
    }
    let moves: Vec<(u32, [(u32, u32, u32, u32, u32); 2])> = t.list.iter().filter_map(|c| if let What::Move(m) = &c.what { Some((c.id, [w.range(&m.from), w.range(&m.to)])) } else { None }).collect();
    if moves.len().saturating_mul(t.list.len()) <= MAX_PAIRS {
        for c in &t.list {
            let within = |r: &(u32, u32, u32, u32, u32), s: u32, row: Option<u32>, col: Option<u32>| r.0 == s && row.is_none_or(|n| n >= r.1 && n <= r.3) && col.is_none_or(|n| n >= r.2 && n <= r.4);
            let at = match &c.what {
                What::Cell { at, .. } if at.now().is_some() => (at.sheet.n, Some(at.row.n), Some(at.col.n)),
                What::Insert { axis, sheet, spans } if sheet.gone == 0 && *axis != Axis::Sheets => match ends(spans) {
                    Some((n, _)) => if *axis == Axis::Rows { (sheet.n, Some(n), None) } else { (sheet.n, None, Some(n)) },
                    None => continue,
                },
                _ => continue,
            };
            for (id, v) in moves.iter().take_while(|m| m.0 < c.id) {
                if v.iter().any(|r| within(r, at.0, at.1, at.2)) {
                    room = room.checked_sub(1)?;
                    needs.entry(w.id(*id, 0)).or_default().push(w.id(c.id, 0));
                }
            }
        }
    }
    // The deletions that took a part of a move are not at the lines it has now. All of them, line by line:
    // that is how it is known whether anything is left of it.
    let mut lines = 0;
    for c in &t.list {
        if let What::Move(m) = &c.what {
            let by: Vec<Span> = [&m.from, &m.to].iter().flat_map(|r| r.rows.iter().chain(&r.cols)).filter(|s| s.line.gone > c.id).copied().collect();
            if by.is_empty() {
                continue;
            }
            let v = needs.entry(w.id(c.id, 0)).or_default();
            for s in by {
                lines += s.n as usize;
                let n = if lines <= MAX_LINES as usize { s.n } else { 1 };
                v.extend((s.line.n..s.line.n + n).map(|k| w.id(s.line.gone, k)));
            }
            v.light_sort();
            v.dedup();
        }
    }
    let mut o = String::from("<table:tracked-changes");
    if !t.recording {
        o.push_str(" table:track-changes=\"false\"");
    }
    if let Some(k) = &t.key {
        let (k, how) = k.split_once('\n').unwrap_or((k, ""));
        let _ = write!(o, " table:protection-key=\"{}\"", escape(k));
        if !how.is_empty() {
            let _ = write!(o, " table:protection-key-digest-algorithm=\"{}\"", escape(how));
        }
    }
    o.push('>');
    for c in &t.list {
        let mut info = format!("<office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date>", escape(t.author(c)), escape(&c.date));
        if let Some(n) = &c.note {
            paragraphs(&mut info, n);
        }
        info.push_str("</office:change-info>");
        let on_it = |id: &str| needs.get(id).filter(|v| !v.is_empty()).map_or(String::new(), |v| format!("<table:dependencies>{}</table:dependencies>", v.iter().map(|x| format!("<table:dependency table:id=\"{x}\"/>")).collect::<String>()));
        if !matches!(c.what, What::Insert { .. }) {
            info.push_str(&on_it(&w.id(c.id, 0)));
        }
        let mut state = match c.state {
            State::Pending => String::new(),
            State::Accepted => " table:acceptance-state=\"accepted\"".into(),
            State::Rejected => " table:acceptance-state=\"rejected\"".into(),
        };
        if c.rejects != 0 && w.ids.contains_key(&c.rejects) {
            let _ = write!(state, " table:rejecting-change-id=\"{}\"", w.id(c.rejects, 0));
        }
        let id = w.id(c.id, 0);
        let _ = match &c.what {
            What::Cell { at, was, .. } => {
                let at = w.spot(at);
                let _ = write!(o, "<table:cell-content-change table:id=\"{id}\"{state}><table:cell-address table:column=\"{}\" table:row=\"{}\" table:table=\"{}\"/>{info}<table:previous", at.2, at.1, at.0);
                if let Some(p) = previous.get(&c.id) {
                    let _ = write!(o, " table:id=\"{}\"", w.id(*p, 0));
                }
                o.push('>');
                cell(&mut o, was, at);
                write!(o, "</table:previous></table:cell-content-change>")
            }
            What::Insert { axis, sheet, spans } => {
                let one = ends(spans).unwrap_or_else(|| {
                    let n = spans.first().map_or(0, |s| w.now(s.line));
                    (n, n)
                });
                for (k, (first, last)) in w.groups.get(&c.id).map_or(&[one][..], |v| v).iter().enumerate() {
                    let id = w.id(c.id, k as u32);
                    let _ = write!(o, "<table:insertion table:id=\"{id}\"{state} table:type=\"{}\" table:position=\"{first}\"", kind(*axis));
                    if last > first {
                        let _ = write!(o, " table:count=\"{}\"", last - first + 1);
                    }
                    if *axis != Axis::Sheets {
                        let _ = write!(o, " table:table=\"{}\"", w.sheet(*sheet));
                    }
                    let _ = write!(o, ">{info}{}</table:insertion>", on_it(&id));
                }
                Ok(())
            }
            What::Delete(d) => {
                for k in 0..d.n {
                    let _ = write!(o, "<table:deletion table:id=\"{}\"{state} table:type=\"{}\" table:position=\"{}\"", w.id(c.id, k), kind(d.axis), w.now(d.at));
                    if d.axis != Axis::Sheets {
                        let _ = write!(o, " table:table=\"{}\"", w.sheet(d.sheet));
                    }
                    if k == 0 && d.n > 1 {
                        let _ = write!(o, " table:multi-deletion-spanned=\"{}\"", d.n);
                    }
                    o.push('>');
                    o.push_str(&info);
                    let mine = inside.get(&(c.id, k));
                    if k > 0 || mine.is_some() {
                        o.push_str("<table:deletions>");
                        if k > 0 {
                            let _ = write!(o, "<table:change-deletion table:id=\"{}\"/>", w.id(c.id, k - 1));
                        }
                        o.push_str(mine.map_or("", |x| x));
                        o.push_str("</table:deletions>");
                    }
                    if let Some(x) = cuts.get(&(c.id, k)) {
                        let _ = write!(o, "<table:cut-offs>{x}</table:cut-offs>");
                    }
                    o.push_str("</table:deletion>");
                }
                Ok(())
            }
            What::Move(m) => {
                let _ = write!(o, "<table:movement table:id=\"{id}\"{state}>");
                for (name, r) in [("source", &m.from), ("target", &m.to)] {
                    let r = w.range(r);
                    let _ = write!(o, "<table:{name}-range-address table:start-column=\"{2}\" table:start-row=\"{1}\" table:start-table=\"{0}\" table:end-column=\"{4}\" table:end-row=\"{3}\" table:end-table=\"{0}\"/>", r.0, r.1, r.2, r.3, r.4);
                }
                o.push_str(&info);
                if let Some(x) = covered.get(&c.id) {
                    let _ = write!(o, "<table:deletions>{x}</table:deletions>");
                }
                write!(o, "</table:movement>")
            }
            What::Rejection => write!(o, "<table:rejection table:id=\"{id}\"{state}>{info}</table:rejection>"),
        };
    }
    o.push_str("</table:tracked-changes>");
    Some(o)
}

/// A change as the file has it.
struct Raw {
    n: Node,
    /// The number it will have.
    id: u32,
    author: u16,
}
/// Something inside a deletion or a move: another change or a cell.
struct Inside<'a> {
    id: Option<usize>,
    cell: Option<&'a Node>,
    /// Column and row.
    at: Option<(u32, u32, u32)>,
}
fn address(n: &Node) -> Option<(u32, u32, u32)> {
    let a = n.child("cell-address")?;
    Some((a.num("table")?, a.num("row")?, a.num("column")?))
}
fn was_of(n: &Node, from_1904: bool) -> Was {
    let mut w = Was::empty();
    let text = || n.children.iter().filter(|p| p.is("p")).map(|p| &*p.text).collect::<Vec<_>>().join("\n");
    w.value = match n.attr("y") {
        Some("n") => n.num::<f64>("v").filter(|v| v.is_finite()).map_or(Value::Empty, |v| Value::Num(if from_1904 && n.attr("dated").is_some() { v - 1462. } else { v })),
        Some("b") => Value::Log(n.attr("v") == Some("true")),
        Some("t") => Value::Txt(text()),
        _ => Value::Empty,
    };
    if n.attr("covered").is_some() {
        return Was { array: Fills::Same, ..Was::empty() };
    }
    if let Some(f) = n.attr("f").filter(|f| !f.is_empty()) {
        w.formula = Some(f.into());
        if let (Some(r), Some(c)) = (n.num("rows"), n.num("cols")) {
            w.array = Fills::Fixed(r, c);
        }
    }
    w
}
/// A cell that a deletion of rows and one of columns took is said in both, at the place of the next one
/// there is now, and before it. Here it is once, in the two lines it was in.
fn of_two(alone: &[Alone], ghosts: &mut [(Result<Spot, usize>, Was)], place: &[Option<Spot>], steps: &mut usize) -> Option<()> {
    let mut v: Vec<((Line, u32, u32), Axis, Line, usize)> = alone.iter().filter_map(|a| Some(((ghosts[a.ghost].0.as_ref().ok()?.sheet, a.at.0, a.at.1), a.axis, a.line, a.ghost))).collect();
    v.light_sort_by_key(|x| (x.0, x.1 as u8, x.2, x.3));
    // Those that have a change of their own are named by it, and are not here.
    let named: HashSet<(Line, Line)> = place.iter().flatten().filter(|s| s.row.gone != 0 && s.col.gone != 0).map(|s| (s.row, s.col)).collect();
    for x in v.chunk_by(|a, b| a.0 == b.0) {
        let (rows, cols) = x.split_at(x.partition_point(|x| x.1 as u8 == Axis::Rows as u8));
        if rows.is_empty() || cols.is_empty() {
            continue;
        }
        let rows: Vec<_> = rows.chunk_by(|a, b| a.2 == b.2).collect();
        let cols: Vec<_> = cols.chunk_by(|a, b| a.2 == b.2).collect();
        *steps += rows.len().saturating_mul(cols.len());
        if *steps > MAX_STEPS {
            return None;
        }
        // One of a line is not of two if there is one for each line of the others already: the last one,
        // or the first one when LibreOffice has saved again what it read. It is the one that is like none.
        let up_to = |n: usize, others: usize| if n > others { n - 1 } else { n };
        let free = |r: Line, c: Line| !named.contains(&(r, c));
        let mut left: Vec<(usize, Vec<usize>)> = cols.iter().map(|c| (up_to(c.len(), rows.iter().filter(|r| free(r[0].2, c[0].2)).count()), c.iter().map(|x| x.3).collect())).collect();
        // First those that have as many as there can be: of the others, some may be missing.
        let mut rows: Vec<_> = rows.into_iter().map(|r| (r, (0..cols.len()).filter(|k| free(r[0].2, cols[*k][0].2)).collect::<Vec<usize>>())).collect();
        rows.light_sort_by_key(|(r, others)| (others.len() + 1).saturating_sub(r.len()));
        for (r, mut others) in rows {
            let mut most = up_to(r.len(), others.len());
            for x in r {
                if most == 0 {
                    break;
                }
                let mut found = None;
                'all: for (o, k) in others.iter().enumerate() {
                    for (n, g) in left[*k].1.iter().enumerate().filter(|_| left[*k].0 > 0) {
                        *steps += 1;
                        if ghosts[*g].1 == ghosts[x.3].1 {
                            found = Some((o, *k, n));
                            break 'all;
                        }
                    }
                }
                if *steps > MAX_STEPS {
                    return None;
                }
                let Some((o, k, n)) = found else { continue };
                others.remove(o);
                most -= 1;
                left[k].0 -= 1;
                let (g, col) = (left[k].1.remove(n), cols[k][0].2);
                if let Ok(s) = &mut ghosts[x.3].0 {
                    s.col = col;
                }
                ghosts[g].0 = ghosts[x.3].0.clone();
            }
        }
    }
    Some(())
}
/// Moves whose cells a later one took or covered cannot be undone before it.
fn held(list: &mut [Arc<Change>]) {
    type Ends = [Option<(usize, Range)>; 2];
    let moves: Vec<(usize, u32, Ends)> = list.iter().enumerate().filter(|c| c.1.state == State::Pending).filter_map(|(k, c)| if let What::Move(m) = &c.what { Some((k, c.id, [m.from.now(), m.to.now()])) } else { None }).collect();
    let known = moves.len().saturating_mul(moves.len()) <= MAX_PAIRS;
    let meet = |a: Option<(usize, Range)>, b: Option<(usize, Range)>| a.zip(b).filter(|(a, b)| a.0 == b.0).and_then(|(a, b)| intersect(a.1, b.1)).is_some();
    for (n, (k, _, [from, to])) in moves.iter().enumerate() {
        let (mut on_from, mut on_to) = (vec![], vec![]);
        if !known {
            on_to.push(NEVER);
        }
        for (_, id, [source, dest]) in moves[n + 1..].iter().filter(|_| known) {
            if meet(*from, *dest) {
                on_from.push(*id);
            }
            if meet(*to, *dest) && to.zip(*dest).is_some_and(|(a, b)| inside(a.1, b.1)) {
                // Nothing says whether it covered them or brought them.
                on_to.push(NEVER);
            } else if meet(*to, *dest) || meet(*to, *source) {
                on_to.push(*id);
            }
        }
        if on_from.is_empty() && on_to.is_empty() {
            continue;
        }
        if let What::Move(m) = &mut Arc::make_mut(&mut list[*k]).what {
            m.from.blocked.extend(on_from);
            m.to.blocked.extend(on_to);
        }
    }
}
/// A cell that only a deletion of rows or columns names: which one of `ghosts`, the first change of
/// that deletion, the line of it and the row and column it says.
struct Alone {
    ghost: usize,
    axis: Axis,
    first: usize,
    line: Line,
    at: (u32, u32),
}
/// The changes of a file of another program, as `odf::sheets` gives them.
/// Whether it is not known which sheet some of them are of goes with them.
pub(crate) fn read(b: &[u8], l: &Workbook) -> R<(Track, bool)> {
    parse(b, l).ok_or_else(|| super::part::BROKEN.to_string())
}
fn parse(b: &[u8], l: &Workbook) -> Option<(Track, bool)> {
    let was_of = |n: &Node| was_of(n, l.f1904);
    let mut r = Reader::of(b).ok()?;
    while r.next().ok()? != Ev::Open {}
    if r.name() != b"tracked-changes" {
        return None;
    }
    let mut t = Track::new(l);
    t.recording = r.attr("on")? == "1";
    t.key = r.attr("key").map(|k| (&*k).into());
    let mut raw: Vec<Raw> = vec![];
    let mut authors: HashMap<String, u16> = HashMap::new();
    let mut texts = 0;
    loop {
        match r.next().ok()? {
            Ev::Open => {
                let n = r.node().ok()?;
                n.walk(&mut |x| texts += x.text.len() + x.attr("f").map_or(0, str::len));
                if raw.len() >= MAX_CHANGES || texts > 2 * MAX_TEXTS {
                    return None;
                }
                let name = n.attr("author").unwrap_or("").to_string();
                let author = match authors.get(&name) {
                    Some(a) => *a,
                    None => {
                        let a = t.author_id(&name).ok()?;
                        authors.insert(name, a);
                        a
                    }
                };
                raw.push(Raw { n, id: 0, author });
            }
            Ev::Close => break,
            Ev::End => return None,
            Ev::Text => {}
        }
    }
    // From the first to the last: their numbers say it, if they are like those of LibreOffice.
    let number = |x: &Raw| x.n.attr("id").and_then(|i| i.strip_prefix("ct")).and_then(|i| i.parse::<u32>().ok());
    if raw.iter().all(|x| number(x).is_some()) {
        raw.light_sort_by_key(|x| number(x));
    }
    let mut ids: HashMap<String, usize> = HashMap::with_capacity(raw.len());
    for (k, x) in raw.iter_mut().enumerate() {
        x.id = k as u32 + 1;
        // Two with the same one.
        if ids.insert(x.n.attr("id")?.to_string(), k).is_some() {
            return None;
        }
    }
    let raw = &raw[..];
    let find = |n: &Node| n.attr("id").and_then(|i| ids.get(i).copied());
    let state = |k: usize| match raw[k].n.attr("state") {
        Some("accepted") => State::Accepted,
        Some("rejected") => State::Rejected,
        _ => State::Pending,
    };
    let within = |k: usize| -> Vec<Inside> {
        // What a rejected one took is there again.
        if state(k) == State::Rejected {
            return vec![];
        }
        raw[k].n.child("deletions").iter().flat_map(|d| &d.children).map(|x| Inside { id: find(x), cell: x.child("cell"), at: address(x) }).collect()
    };
    // The lines deleted at once: which deletion each one is of, and which of its lines.
    let mut line: Vec<Option<(usize, u32)>> = vec![None; raw.len()];
    let mut sizes: HashMap<usize, u32> = HashMap::new();
    let mut left = 0u32;
    for k in 0..raw.len() {
        let x = &raw[k].n;
        if !x.is("deletion") {
            continue;
        }
        if let Some((first, n)) = k.checked_sub(1).and_then(|p| line[p]) {
            let p = &raw[k - 1];
            let place = x.attr("type") != Some("table") && ["type", "table", "position"].iter().all(|a| p.n.attr(a) == x.attr(a)) && state(k) == state(k - 1);
            // LibreOffice deletes a sheet by columns, and then only the date says that they go
            // together: here it has no fractions of a second, and nothing has to be guessed.
            let when = |n: &Node| n.attr("date").filter(|d| d.len() > 19).and_then(|d| d.get(..19)).map(String::from);
            if place && (left > 0 || p.author == raw[k].author && when(x).is_some() && when(&p.n) == when(x)) && within(k).iter().any(|i| i.id == Some(k - 1) && i.cell.is_none()) {
                line[k] = Some((first, n + 1));
                *sizes.entry(first).or_default() += 1;
                left = left.saturating_sub(1);
                continue;
            }
        }
        line[k] = Some((k, 0));
        sizes.insert(k, 1);
        left = x.num::<u32>("multi-deletion-spanned").unwrap_or(1).saturating_sub(1);
    }
    let axis = |n: &Node| match n.attr("type") {
        Some("row") => Some(Axis::Rows),
        Some("column") => Some(Axis::Columns),
        Some("table") => Some(Axis::Sheets),
        _ => None,
    };
    // All the changes of a cell have the place of the first one.
    let mut root: Vec<usize> = (0..raw.len()).collect();
    let mut place: Vec<Option<Spot>> = vec![None; raw.len()];
    for k in 0..raw.len() {
        let x = &raw[k].n;
        if !x.is("cell-content-change") {
            continue;
        }
        let (i, f, c) = address(x)?;
        place[k] = Some(Spot { sheet: Line::at(i), row: Line::at(f), col: Line::at(c), under: 0 });
        if let Some(p) = x.child("previous").and_then(&find).filter(|p| *p < k && place[*p].is_some()) {
            root[k] = root[p];
        }
    }
    // Those deleted and moved, in what is later.
    let mut ghosts: Vec<(Result<Spot, usize>, Was)> = vec![];
    // Those of them that nobody else names, with the deletion that says them.
    let mut alone: Vec<Alone> = vec![];
    let mut cut: HashMap<usize, Vec<Line>> = HashMap::new();
    let mut whole: HashSet<usize> = HashSet::new();
    // The line of a later deletion that follows an earlier one, and the deleted sheet of a change.
    let mut nested: HashMap<usize, Line> = HashMap::new();
    let mut of_sheet: HashMap<usize, Line> = HashMap::new();
    // Deletions that go before another one at the same line.
    let mut before: HashMap<usize, Vec<usize>> = HashMap::new();
    let (mut steps, mut unsure) = (0, false);
    for k in 0..raw.len() {
        let x = &raw[k].n;
        let me = raw[k].id;
        if x.is("movement") {
            let to = x.child("target-range-address")?;
            let (f0, c0): (u32, u32) = (to.num("start-row")?, to.num("start-column")?);
            for i in within(k) {
                let Some(cell) = i.cell else { continue };
                if let Some(c) = i.id.filter(|c| *c < k).map(|c| root[c]) {
                    let Some(s) = &mut place[c] else { continue };
                    if let (Some(f), Some(c)) = (s.row.n.checked_sub(f0), s.col.n.checked_sub(c0)) {
                        if s.now().is_some() {
                            *s = Spot { under: me, row: Line::at(f), col: Line::at(c), ..*s };
                        }
                    }
                    ghosts.push((Err(c), was_of(cell)));
                } else if let Some((s, f, c)) = i.at {
                    if let (Some(f), Some(c)) = (f.checked_sub(f0), c.checked_sub(c0)) {
                        ghosts.push((Ok(Spot { sheet: Line::at(s), row: Line::at(f), col: Line::at(c), under: me }), was_of(cell)));
                    }
                }
            }
            continue;
        }
        let Some((first, n)) = line[k] else { continue };
        let (axis, mine) = (axis(x)?, Line { gone: raw[first].id, n });
        // LibreOffice does not say what a sheet deleted here had: the changes before it with its
        // number are of it or of the next one. They stay with it, where no cell can be taken for
        // another one.
        if axis == Axis::Sheets && state(k) == State::Pending && x.child("deletions").is_none_or(|d| d.children.is_empty()) {
            let p = x.num::<u32>("position")?;
            let mut any = false;
            for (c, y) in raw[..k].iter().enumerate() {
                steps += 1;
                if of_sheet.contains_key(&c) || whole.contains(&c) {
                    continue;
                }
                if y.n.attr("type") == Some("table") {
                    if y.n.is("insertion") && y.n.num::<u32>("position").is_some_and(|a| a <= p && p - a < y.n.num("count").unwrap_or(1).max(1)) {
                        whole.insert(c);
                        cut.entry(c).or_default().push(mine);
                        any = true;
                    }
                    continue;
                }
                let table = |n: &str| y.n.child(n).and_then(|r| r.num::<u32>("start-table"));
                let here = match &place[root[c]] {
                    Some(s) => s.sheet == Line::at(p),
                    None => [y.n.num("table"), table("source-range-address"), table("target-range-address")].contains(&Some(p)),
                };
                if here {
                    of_sheet.insert(line[c].map_or(c, |x| x.0), mine);
                    any = true;
                }
            }
            place[..k].iter_mut().flatten().chain(ghosts.iter_mut().filter_map(|g| g.0.as_mut().ok())).filter(|s| s.sheet == Line::at(p)).for_each(|s| s.sheet = mine);
            unsure |= any;
            steps += ghosts.len();
            if steps > MAX_STEPS {
                return None;
            }
        }
        for i in within(k) {
            let put = |s: &mut Spot| {
                let x = match axis {
                    Axis::Rows => &mut s.row,
                    Axis::Columns => &mut s.col,
                    Axis::Sheets => &mut s.sheet,
                };
                if x.gone == 0 {
                    *x = mine;
                }
            };
            match (i.cell, i.id.filter(|c| *c < k)) {
                (Some(cell), Some(c)) => {
                    let c = root[c];
                    if let Some(s) = place[c].as_mut().filter(|s| s.under == 0 || axis == Axis::Sheets) {
                        put(s);
                        ghosts.push((Err(c), was_of(cell)));
                    }
                }
                (Some(cell), None) => {
                    if let Some((s, f, c)) = i.at {
                        let mut s = Spot { sheet: Line::at(s), row: Line::at(f), col: Line::at(c), under: 0 };
                        put(&mut s);
                        if axis != Axis::Sheets {
                            alone.push(Alone { ghost: ghosts.len(), axis, first, line: mine, at: (f, c) });
                        }
                        ghosts.push((Ok(s), was_of(cell)));
                    }
                }
                // Only a deleted sheet has lines of the two kinds.
                (None, Some(c)) if axis != Axis::Sheets && raw[c].n.attr("type").is_some_and(|t| t != kind(axis)) => {}
                (None, Some(c)) => match line[c] {
                    Some((d, _)) if d == first => {}
                    Some((d, _)) if axis == Axis::Sheets && raw[c].n.attr("type") != Some("table") => drop(of_sheet.insert(d, mine)),
                    Some((d, _)) if n > 0 => drop(nested.entry(d).or_insert(mine)),
                    Some((d, _)) => before.entry(first).or_default().push(d),
                    None if raw[c].n.is("insertion") && raw[c].n.attr("type") == Some(kind(axis)) => {
                        whole.insert(c);
                        cut.entry(c).or_default().push(mine);
                    }
                    None => drop(of_sheet.insert(c, mine)),
                },
                (None, None) => {}
            }
        }
        for x in x.child("cut-offs").iter().flat_map(|c| c.all_items("insertion-cut-off")).filter(|_| state(k) != State::Rejected) {
            if let Some(c) = find(x).filter(|c| *c < k && raw[*c].n.is("insertion") && raw[*c].n.attr("type") == Some(kind(axis))) {
                cut.entry(c).or_default().push(mine);
            }
        }
    }
    // What a move covered in a sheet that is no longer there.
    let there = |s: &mut Spot| {
        if let Some(x) = (s.under as usize).checked_sub(1).and_then(|k| of_sheet.get(&k)) {
            s.sheet = *x;
        }
    };
    place.iter_mut().flatten().for_each(there);
    ghosts.iter_mut().filter_map(|g| g.0.as_mut().ok()).for_each(there);
    for a in &alone {
        if let (Ok(s), Some(x)) = (&mut ghosts[a.ghost].0, of_sheet.get(&a.first)) {
            s.sheet = *x;
        }
    }
    of_two(&alone, &mut ghosts, &place, &mut steps)?;
    // The order of those that are at the same line.
    // Most of them go at one of the ends.
    let mut ties: HashMap<(Axis, Line, Line), std::collections::VecDeque<usize>> = HashMap::new();
    let mut seat: HashMap<usize, (Line, Line)> = HashMap::new();
    for (k, x) in raw.iter().enumerate() {
        if line[k].is_none_or(|x| x.0 != k) {
            continue;
        }
        let axis = axis(&x.n)?;
        let (mut sheet, mut at) = (Line::at(x.n.num("table").unwrap_or(0)), Line::at(x.n.num("position")?));
        if axis != Axis::Sheets {
            sheet = of_sheet.get(&k).copied().unwrap_or(sheet);
        }
        at = nested.get(&k).copied().unwrap_or(at);
        seat.insert(k, (sheet, at));
        let v = ties.entry((axis, sheet, at)).or_default();
        let after = before.get(&k).map(|b| b.iter().copied().collect::<HashSet<_>>());
        let place = match &after {
            None => 0,
            Some(b) => v.iter().rposition(|x| {
                steps += 1;
                b.contains(x)
            }).map_or(0, |p| p + 1),
        };
        steps += place.min(v.len() - place);
        if steps > MAX_STEPS {
            return None;
        }
        v.insert(place, k);
    }
    let ties: HashMap<usize, u32> = ties.into_values().flat_map(|v| v.into_iter().enumerate().map(|(n, k)| (k, n as u32))).collect();
    let insertion = |k: usize| -> Option<(Axis, u32, u32, u32)> {
        let x = &raw[k].n;
        let p = x.num("position")?;
        Some((axis(x)?, x.num("table").unwrap_or(0), p, x.num::<u32>("count").unwrap_or(1).max(1).checked_add(p)?))
    };
    for (k, x) in raw.iter().enumerate() {
        if line[k].is_some_and(|l| l.0 != k) {
            continue;
        }
        let what = if x.n.is("cell-content-change") {
            let was = x.n.child("previous").and_then(|p| p.child("cell")).map_or(Was::empty(), was_of);
            // The first cell of an array says what all of them had.
            if was.is_covered() {
                continue;
            }
            What::Cell { at: place[root[k]]?, was, dress: None }
        } else if x.n.is("insertion") {
            let (axis, sheet, first, end) = insertion(k)?;
            let mut spans: Vec<Span> = vec![];
            let mut gone = cut.remove(&k).unwrap_or_default();
            // Of the lines deleted among them, LibreOffice only says that they need this one.
            if !whole.contains(&k) {
                let after = x.n.child("dependencies").into_iter().flat_map(|d| d.all_items("dependency")).filter_map(&find).filter(|d| *d > k && raw[*d].n.is("deletion") && state(*d) == State::Pending);
                let of = after.filter(|d| raw[*d].n.attr("type") == x.n.attr("type") && raw[*d].n.num("table").unwrap_or(0) == sheet);
                gone.extend(of.filter_map(|d| line[d]).map(|(first, n)| Line { gone: raw[first].id, n }));
            }
            gone.light_sort();
            gone.dedup();
            let add = |line: Line, n: u32, spans: &mut Vec<Span>| match spans.last_mut() {
                Some(s) if s.line.gone == line.gone && s.line.n + s.n == line.n => s.n += n,
                _ if n > 0 => spans.push(Span { line, n }),
                _ => {}
            };
            gone.into_iter().for_each(|x| add(x, 1, &mut spans));
            if !whole.contains(&k) {
                // Without those inserted among them.
                let mut others: Vec<(u32, u32)> = x.n.child("dependencies").iter().flat_map(|d| d.all_items("dependency")).filter_map(&find).filter(|d| *d > k && raw[*d].n.is("insertion") && !whole.contains(d)).filter_map(insertion).filter(|d| d.0 == axis && d.1 == sheet && d.2 >= first && d.3 <= end).map(|d| (d.2, d.3)).collect();
                others.sort_unstable();
                let mut p = first;
                for (a, b) in others {
                    add(Line::at(p), a.saturating_sub(p), &mut spans);
                    p = p.max(b);
                }
                add(Line::at(p), end.saturating_sub(p), &mut spans);
            }
            if spans.is_empty() {
                continue;
            }
            What::Insert { axis, sheet: of_sheet.get(&k).copied().filter(|_| axis != Axis::Sheets).unwrap_or(Line::at(sheet)), spans }
        } else if x.n.is("deletion") {
            let (sheet, at) = *seat.get(&k)?;
            What::Delete(Deletion { axis: axis(&x.n)?, sheet, at, tie: ties.get(&k).copied().unwrap_or(0), n: *sizes.get(&k)?, name: None })
        } else if x.n.is("movement") {
            let rect = |n: &str| {
                let r = x.n.child(n)?;
                let v = |a: &str| r.num::<u32>(a);
                let (h, r) = (v("start-table")?, Range { f0: v("start-row")?, c0: v("start-column")?, f1: v("end-row")?, c1: v("end-column")? });
                (r.f0 <= r.f1 && r.c0 <= r.c1 && r.f1 < crate::MAX_ROWS && r.c1 < crate::MAX_COLS).then(|| Rect::new(h as usize, r))
            };
            let (mut from, mut to) = (rect("source-range-address")?, rect("target-range-address")?);
            // One that is no longer what was moved cannot be undone.
            let deleted: Vec<usize> = x.n.child("dependencies").into_iter().flat_map(|d| d.all_items("dependency")).filter_map(&find).filter(|d| *d > k && raw[*d].n.is("deletion") && state(*d) == State::Pending).collect();
            // An end that a deletion took whole says the line that is there now, and it is not of it.
            for axis in [Axis::Rows, Axis::Columns] {
                let of = |r: &Rect| if axis == Axis::Rows { r.rows[0] } else { r.cols[0] };
                let sizes = [of(&from).n, of(&to).n];
                for end in [&mut from, &mut to] {
                    let Span { line: at, n } = of(end);
                    if n != 1 || sizes[0].min(sizes[1]) != 1 {
                        continue;
                    }
                    let mut those = deleted.iter().filter(|d| raw[**d].n.attr("type") == Some(kind(axis)));
                    // With some of its lines left, it would say as many as there are.
                    if sizes[0] != sizes[1] && those.clone().count() < sizes[0].max(sizes[1]) as usize {
                        continue;
                    }
                    let by = those.find(|d| {
                        let d = &raw[**d].n;
                        sizes[0] != sizes[1] || d.num::<u32>("position") == Some(at.n) && Line::at(d.num::<u32>("table").unwrap_or(0)) == end.sheet
                    });
                    if let Some((first, n)) = by.and_then(|d| line[*d]) {
                        let line = Line { gone: raw[first].id, n };
                        if axis == Axis::Rows { end.rows[0].line = line } else { end.cols[0].line = line }
                    }
                }
            }
            if from.rows[0].n != to.rows[0].n || from.cols[0].n != to.cols[0].n || of_sheet.contains_key(&k) || !deleted.is_empty() {
                from.blocked.push(NEVER);
                to.blocked.push(NEVER);
            }
            // The ends that went with a sheet are nowhere now.
            if let Some(s) = of_sheet.get(&k) {
                let gone = raw.get(s.gone as usize - 1).and_then(|d| d.n.num::<u32>("position")).map(|p| Line::at(p.min((l.sheets.len() as u32).saturating_sub(1))));
                // One in lines that were deleted is of the sheet of that deletion.
                let of = |r: &Rect| r.rows.iter().chain(&r.cols).filter(|x| x.line.gone != 0).all(|x| of_sheet.get(&(x.line.gone as usize - 1)) == Some(s));
                [&mut from, &mut to].into_iter().filter(|r| Some(r.sheet) == gone && of(r)).for_each(|r| r.sheet = *s);
            }
            What::Move(Box::new(Moved { from, to }))
        } else if x.n.is("rejection") {
            What::Rejection
        } else {
            continue;
        };
        let rejects = x.n.attr("rejects").and_then(|i| ids.get(i)).map_or(0, |k| raw[*k].id);
        let note = x.n.child("note").map(|n| n.text.as_str()).filter(|n| !n.is_empty()).map(Into::into);
        t.list.push(Arc::new(Change { id: x.id, author: x.author, date: x.n.attr("date").unwrap_or("").into(), note, state: state(k), rejects, what }));
    }
    held(&mut t.list);
    t.next = raw.len() as u32 + 1;
    let mut there = HashSet::new();
    let ghosts: Vec<Ghost> = ghosts.into_iter().filter_map(|(s, was)| {
        let at = match s {
            Ok(s) => s,
            Err(k) => place[k]?,
        };
        (at.now().is_none() && there.insert(at) && (was.is_covered() || !was.is_empty())).then_some(Ghost { at, was })
    }).collect();
    t.ghosts = Arc::new(ghosts);
    t.weigh();
    (t.items() <= MAX_CHANGES && t.is_sound(l)).then_some((t, unsure))
}
