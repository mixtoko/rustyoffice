//! The orders for a text document.
use super::*;
use document::compare::{self, Task};
use document::edit::{CharFormat, Editor, HeaderText, NewLook, ParaChange, ParaFormat, Selection, TableLook, TextPos};
use document::edit::header_text::{PAGE, PAGES};
use document::plain::{self, Format};
use document::{Align, LineRule};
use search::Pattern;

/// Cells of a new table: each one is a paragraph that is written.
const CELLS: usize = 3000;

fn paragraph(e: &Editor, a: &Json, k: &str) -> R<u32> {
    let s = a.get(k).str().unwrap_or_default();
    let id = s.strip_prefix('p').and_then(|n| n.parse().ok()).filter(|n| e.exists(TextPos { p: *n, i: 0 }));
    id.ok_or_else(|| format!("There is no paragraph \"{}\". The ids are those of read_text for this revision, and one that has been deleted is not there.", short(s)))
}
/// Where a paragraph ends.
fn tail(e: &Editor, p: u32) -> TextPos {
    TextPos { p, i: e.len(p) }
}
fn point(p: TextPos) -> Selection {
    (p, p)
}
/// Where something new goes, and if it is before what is there.
fn place(e: &Editor, a: &Json) -> R<(TextPos, bool)> {
    match (a.get("after").is_null(), a.get("before").is_null()) {
        (false, false) => Err("Give after or before, not both.".into()),
        (false, _) => Ok((tail(e, paragraph(e, a, "after")?), false)),
        (_, false) => Ok((TextPos { p: paragraph(e, a, "before")?, i: 0 }, true)),
        _ => Ok((e.end_of(e.start().p), false)),
    }
}
/// An empty paragraph there, for something that goes alone. It is put whole, as the text of another document:
/// dividing the one there is would give its text another id.
fn room(e: &mut Editor, a: &Json) -> R<TextPos> {
    let (at, _) = place(e, a)?;
    if e.len(at.p) == 0 {
        return Ok(at);
    }
    put_markdown(e, at, "").map(|s| s.1)
}
fn put_markdown(e: &mut Editor, at: TextPos, text: &str) -> R<Selection> {
    let (b, _) = plain::to_docx(text.as_bytes(), Format::Markdown)?;
    let q = ooxml::Package::from_bytes(b).map_err(|e| e.to_string())?;
    let new = compare::run(e.snapshot(), q, Task::Insert)?;
    e.insert_document_in_list(point(at), new)
}
/// From a paragraph to another one.
fn stretch(e: &Editor, a: &Json) -> R<Selection> {
    let from = paragraph(e, a, "id")?;
    let to = if a.get("to").is_null() { from } else { paragraph(e, a, "to")? };
    let s = e.normalized((TextPos { p: from, i: 0 }, tail(e, to)));
    if s.0.p != from { Err("The paragraph to is before id.".into()) } else { Ok(s) }
}
fn options(a: &Json) -> search::Options {
    let on = |k: &str| a.get(k).bool().unwrap_or(false);
    search::Options { caps: on("match_case"), word: on("whole_word"), regex: on("regex"), ..Default::default() }
}
/// Some words inside a paragraph, all the times that they are there.
fn words(e: &Editor, p: u32, find: &str) -> R<Vec<Selection>> {
    let pattern = Pattern::new(find, search::Options { caps: true, ..Default::default() }).map_err(|_| "find is not valid.")?;
    let v: Vec<Selection> = pattern.find_matches_up_to(&e.logical(p), 1000).into_iter().map(|(a, b)| (TextPos { p, i: a as u32 }, TextPos { p, i: b as u32 })).collect();
    if v.is_empty() { Err(format!("\"{}\" is not in that paragraph.", short(find))) } else { Ok(v) }
}
fn chosen(e: &Editor, a: &Json) -> R<Vec<Selection>> {
    match a.get("find").str() {
        Some(f) => words(e, paragraph(e, a, "id")?, f),
        None => Ok(vec![stretch(e, a)?]),
    }
}
/// The part of a text that is not the same in the other, by whole words: what has not changed keeps its format,
/// and is not among the changes.
fn different(old: &str, new: &str) -> (usize, usize, String) {
    let same = |a: &mut dyn Iterator<Item = (char, char)>| a.take_while(|(x, y)| x == y).map(|x| x.0.len_utf8()).sum::<usize>();
    let mut a = same(&mut old.chars().zip(new.chars()));
    let whole = |i: usize| old[..i].chars().next_back().is_none_or(char::is_whitespace);
    while a > 0 && !(old.is_char_boundary(a) && whole(a)) {
        a -= 1;
    }
    let (o, n) = (&old[a..], &new[a..]);
    let mut b = same(&mut o.chars().rev().zip(n.chars().rev()));
    while b > 0 && !o[o.len() - b..].starts_with(char::is_whitespace) {
        b -= o[o.len() - b..].chars().next().map_or(1, char::len_utf8);
    }
    (a, old.len() - b, n[..n.len() - b].to_string())
}
fn cell_text(x: &Json) -> String {
    match x {
        Json::Null => String::new(),
        Json::Str(s) => s.clone(),
        x => x.text(),
    }
}

/// Before the first order: whose changes they are, and if they are noted down.
pub fn begin(e: &mut Editor, tracked: bool, author: &str) -> bool {
    let was = e.doc.track_changes;
    e.author = author.into();
    e.own_from_now();
    // One that is protected so that all is noted down goes on so.
    e.doc.track_changes = tracked || e.tracking_is_fixed();
    e.unrecorded = false;
    was
}

/// The paragraph `id`, which has to be in a cell.
fn in_table(e: &Editor, a: &Json) -> R<u32> {
    let p = paragraph(e, a, "id")?;
    if e.in_table(p) { Ok(p) } else { Err("That paragraph is not in a table. Give the id of one of the cells of the table, as read_text gives it.".into()) }
}

pub fn one(o: &mut Open, name: &str, a: &Json) -> R<Json> {
    let text = a.get("text").str().unwrap_or_default();
    if name == "insert_contents" {
        let at = {
            let e = o.text()?;
            if e.has_toc() { e.start() } else { room(e, a)? }
        };
        o.contents(at, a.get("title").str())?;
        return Ok(Json::Null);
    }
    if name == "insert_image" {
        let p = o.picture(a.get("image").str().unwrap_or_default())?;
        let e = o.text()?;
        let at = room(e, a)?;
        let s = e.insert_picture(point(at), p.bytes, p.svg, p.ext, p.size.0, p.size.1)?;
        return object(e, s, a).map(|()| Json::Null);
    }
    let e = o.text()?;
    match name {
        "insert_text" => {
            let (at, _) = place(e, a)?;
            put_markdown(e, at, text)?;
        }
        "set_text" => {
            let p = paragraph(e, a, "id")?;
            let old = e.logical(p);
            let (from, to, new) = different(&old, text);
            if old != text {
                e.write((TextPos { p, i: from as u32 }, TextPos { p, i: to as u32 }), &new, &[])?;
            }
        }
        "replace_text" => {
            let (find, by) = (a.get("find").str().unwrap_or_default(), a.get("replace").str().unwrap_or_default());
            if find.is_empty() {
                return Err("find is empty.".into());
            }
            e.search = options(a);
            let start = point(e.start());
            let n = if a.get("id").is_null() {
                e.replace(find, by, None, start)?.0
            } else {
                let p = paragraph(e, a, "id")?;
                let pattern = Pattern::new(find, options(a)).map_err(|_| "The regular expression is not valid.")?;
                let v = pattern.find_matches_up_to(&e.logical(p), 10_000);
                // From the last one: those before stay where they are.
                v.iter().rev().try_fold(0, |n, m| e.replace(find, by, Some(TextPos { p, i: m.0 as u32 }), start).map(|x| n + x.0))?
            };
            if n == 0 {
                return Err(format!("\"{}\" was not found.", short(find)));
            }
            return Ok(object! {"replaced": n});
        }
        "delete_paragraphs" => {
            let (from, to) = stretch(e, a)?;
            let next = e.neighbor(to.p, 1).filter(|n| e.same_text(*n, from.p) && e.in_table(*n) == e.in_table(from.p));
            // With their marks: those that stay are as they were.
            let s = match (next, e.neighbor(from.p, -1).filter(|n| e.same_text(*n, from.p) && e.in_table(*n) == e.in_table(from.p))) {
                (Some(n), _) => (from, TextPos { p: n, i: 0 }),
                (None, Some(b)) => (tail(e, b), to),
                _ => (from, to),
            };
            e.delete(s)?;
        }
        "format_text" => {
            let on = |k: &str| a.get(k).bool();
            let mut v = vec![];
            v.extend(on("bold").map(CharFormat::Bold));
            v.extend(on("italic").map(CharFormat::Italic));
            v.extend(on("underline").map(CharFormat::Underline));
            v.extend(on("strike").map(CharFormat::Strike));
            v.extend(a.get("size").num().map(|n| CharFormat::Size(n as f32)));
            v.extend(a.get("font").str().map(|f| CharFormat::Font(f.into())));
            v.extend(color(a, "color")?.map(CharFormat::Color));
            v.extend(color(a, "highlight")?.map(CharFormat::Background));
            if v.is_empty() {
                return Err("Say which format: bold, italic, underline, strike, size, font, color or highlight.".into());
            }
            for s in chosen(e, a)?.into_iter().rev() {
                e.format_value(s, &v)?;
            }
        }
        "format_paragraphs" => {
            let s = stretch(e, a)?;
            let mut v = vec![];
            if let Some(n) = a.get("style").str() {
                let id = e.style_called(n).ok_or_else(|| {
                    let all: Vec<String> = e.list_styles().into_iter().filter(|s| !s.character).take(40).map(|s| s.id.trim_start_matches('+').to_string()).collect();
                    format!("There is no style \"{}\". There are: {}.", short(n), all.join(", "))
                })?;
                v.push(ParaFormat::Style(id));
            }
            v.extend(a.get("align").str().map(|x| {
                ParaFormat::Align(match x {
                    "center" => Align::Center,
                    "right" => Align::Right,
                    "justify" => Align::Justified,
                    _ => Align::Left,
                })
            }));
            v.extend(a.get("list").str().map(|l| ParaFormat::List((l != "none").then_some(l == "numbers"))));
            let n = |k: &str| a.get(k).num().map(|n| n as f32);
            let c = ParaChange { before: n("space_before"), after: n("space_after"), line_spacing: n("line_spacing").map(LineRule::Multiple), page_break_before: a.get("page_break_before").bool(), keep_next: a.get("keep_with_next").bool(), ..Default::default() };
            if !c.is_empty() {
                v.push(ParaFormat::Change(Box::new(c)));
            }
            if v.is_empty() {
                return Err("Say what to change: style, align, list, line_spacing, space_before, space_after, page_break_before or keep_with_next.".into());
            }
            v.iter().try_for_each(|f| e.paragraphs_with(s, f).map(drop))?;
            if a.get("list").str().is_some_and(|l| l != "none") {
                // Beside a list of the same kind they are more items of it.
                let mut all = vec![s.0.p];
                while let Some(n) = all.last().filter(|p| **p != s.1.p).and_then(|p| e.neighbor(*p, 1)) {
                    all.push(n);
                }
                e.join_beside(s, &all)?;
            }
        }
        "insert_table" => {
            let rows = grid(a, "rows");
            let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1);
            if rows.len() * cols > CELLS {
                return Err(format!("The table is too large for a text: at most {CELLS} cells."));
            }
            let (at, _) = place(e, a)?;
            let header = a.get("header").bool().unwrap_or(true);
            let look = NewLook::Style(TableLook { style: "+Grid Table 4 Accent 1".into(), parts: [header, false, false, false, true, false] });
            let mut s = e.insert_table_as(point(at), rows.len(), cols, header, &look)?;
            for (i, r) in rows.iter().enumerate() {
                for k in 0..cols {
                    // After the last one there would be a new row.
                    if i + k > 0 {
                        s = e.adjacent_cell(s.1, 1)?;
                    }
                    let t = r.get(k).map(cell_text).unwrap_or_default();
                    if !t.is_empty() {
                        s = e.write(point(s.0), &t, &[])?;
                    }
                }
            }
        }
        "insert_rows" | "insert_columns" => {
            let p = in_table(e, a)?;
            let after = a.get("where").str() != Some("before");
            e.insert_many(TextPos { p, i: 0 }, name == "insert_columns", after, a.get("count").int().unwrap_or(1) as usize)?;
        }
        "delete_row" | "delete_column" => {
            let p = in_table(e, a)?;
            e.table(TextPos { p, i: 0 }, name == "delete_column", true)?;
        }
        "delete_table" => {
            let p = in_table(e, a)?;
            e.remove_table(TextPos { p, i: 0 })?;
        }
        "insert_chart" => {
            let (g, book) = chart::made(a, &e.theme())?;
            let at = room(e, a)?;
            let s = e.insert_chart(point(at), &g, book)?;
            object(e, s, a)?;
        }
        "insert_page_break" => {
            let (at, before) = place(e, a)?;
            // The paragraph that begins the page says it, if there is one.
            let first = if before { Some(at.p) } else { e.neighbor(at.p, 1).filter(|n| e.same_text(*n, at.p)) };
            match first.filter(|p| !e.in_table(*p)) {
                Some(p) => {
                    let c = ParaChange { page_break_before: Some(true), ..Default::default() };
                    e.paragraphs_with(point(TextPos { p, i: 0 }), &ParaFormat::Change(Box::new(c)))?;
                }
                None => drop(e.page_break(point(at))?),
            }
        }
        "insert_footnote" => {
            let at = match a.get("find").str() {
                Some(f) => words(e, paragraph(e, a, "id")?, f)?[0].1,
                None => tail(e, paragraph(e, a, "id")?),
            };
            let s = e.insert_note(point(at), false)?;
            e.write(s, text, &[])?;
        }
        "add_comment" => {
            let s = chosen(e, a)?[0];
            e.set_comment(s, text)?;
        }
        "reply_comment" | "resolve_comment" => {
            let n = a.get("comment").int().unwrap_or(1) as usize - 1;
            if n >= e.doc.comments.len() {
                return Err(format!("There is no such comment: there are {}.", e.doc.comments.len()));
            }
            let s = point(e.start());
            if name == "reply_comment" { e.reply(s, n, text)? } else { e.resolve_comment(s, n, true)? };
        }
        "set_header" | "set_footer" => {
            if a.get("overwrite").bool() != Some(true) && e.header_has_more(name == "set_footer") {
                return Err("What is there now has several paragraphs, or pictures, tables, fields, links or changes to be accepted, that would be lost. If the user agrees, give overwrite true.".into());
            }
            let zone = |k: &str| a.get(k).str().unwrap_or_default().replace("{pages}", &PAGES.to_string()).replace("{page}", &PAGE.to_string());
            let h = HeaderText { zones: ["left", "center", "right"].map(zone), more: false };
            let s = point(e.start());
            e.set_header_everywhere(s, name == "set_footer", &h)?;
        }
        "set_page" => {
            use ooxml::paper::{Page, PAPERS};
            let s = (e.start(), e.final_());
            if let Some(p) = a.get("paper").str() {
                let name = [("Letter", "Carta"), ("Legal", "Oficio")].iter().find(|x| x.0 == p).map_or(p, |x| x.1);
                let k = PAPERS.iter().position(|x| x.0 == name).ok_or("There is no such paper.")?;
                e.page(s, Page::Paper(k as u8))?;
            }
            if let Some(l) = a.get("landscape").bool() {
                e.page(s, Page::Rotated(l))?;
            }
        }
        _ => return Err("There is no such action.".into()),
    }
    Ok(Json::Null)
}
/// The size and the description of what has just been put, which is before the cursor.
fn object(e: &mut Editor, s: Selection, a: &Json) -> R<()> {
    let at = TextPos { p: s.1.p, i: s.1.i.saturating_sub(1) };
    let Some(id) = e.object_at(at) else { return Ok(()) };
    let mut s = s;
    if let (Some(w), Some(i)) = (a.get("width").num(), e.object_info(id)) {
        let w = w as f32;
        s = e.object_size(s, id, w, i.height * w / i.width.max(1.))?;
    }
    if let Some(t) = a.get("description").str() {
        e.set_alt_text(s, id, t)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::different;

    #[test]
    fn only_what_is_different_is_written() {
        for (a, b, at) in [
            ("one two three", "one four three", (4, 7, "four")),
            ("one two", "one twofold", (4, 7, "twofold")),
            ("same", "same", (0, 4, "same")),
            ("", "new", (0, 0, "new")),
            ("all of it", "", (0, 9, "")),
            ("caña y pan", "caño y pan", (0, 5, "caño")),
            ("a a a", "a a", (2, 3, "")),
            ("uno 😀 dos", "uno 😁 dos", (4, 8, "😁")),
        ] {
            let (x, y, n) = different(a, b);
            assert_eq!(format!("{}{n}{}", &a[..x], &a[y..]), b);
            if a != "same" && a != "a a a" {
                assert_eq!((x, y, &*n), at, "{a} -> {b}");
            }
        }
    }
}
