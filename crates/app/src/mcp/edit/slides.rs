//! The orders for a presentation.
use super::*;
use crate::ui::Fit;
use presentation::edit::{BodyPos, Editor, NewCell, OutlineSlide, ParaFormat, TextFormat, ROW_HEIGHT};
use presentation::FillLook;
use search::Pattern;
use std::collections::HashMap;

/// The slide that is said, from 1.
fn slide(e: &Editor, a: &Json, k: &str) -> R<usize> {
    let n = a.get(k).int().unwrap_or(0);
    if n >= 1 && n as usize <= e.num() { Ok(n as usize - 1) } else { Err(format!("There is no slide {n}: there are {}.", e.num())) }
}
/// A main text as it is written: two spaces, or a tab, are a level.
fn points(s: &str) -> Vec<(u8, String)> {
    let one = |l: &str| {
        let t = l.trim_start();
        let wide: usize = l[..l.len() - t.len()].chars().map(|c| if c == '\t' { 2 } else { 1 }).sum();
        let t = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).unwrap_or(t);
        ((wide / 2).min(8) as u8, t.trim_end().to_string())
    };
    s.lines().map(one).collect()
}
fn bbox(a: &Json) -> Option<[f32; 4]> {
    let v: Vec<f32> = a.get("box").list()?.iter().filter_map(|x| x.num()).map(|n| n as f32).collect();
    v.try_into().ok()
}
fn sized(b: Option<[f32; 4]>) -> R<Option<[f32; 4]>> {
    if b.is_some_and(|b| b[2] < 1. || b[3] < 1.) { Err("The width and the height of box must be larger than 0.".into()) } else { Ok(b) }
}
/// A shape and the text that it has.
fn body(o: &mut Open, i: usize, a: &Json) -> R<(u32, u32)> {
    let id = shape(o, i, a)?;
    o.shapes(i)?.into_iter().find(|s| s.0 == id).map_or(Err("That shape has no text.".into()), |s| match s.1 {
        Some(b) => Ok((id, b)),
        None if !s.2.is_empty() => Err("That shape is a table: here only what its cells say can be changed, with set_cells.".into()),
        None => Err("That shape has no text.".into()),
    })
}
fn shape(o: &mut Open, i: usize, a: &Json) -> R<u32> {
    let id = a.get("id").int().unwrap_or(0);
    o.shapes(i)?.iter().map(|s| s.0).find(|s| i64::from(*s) == id).ok_or_else(|| format!("There is no shape {id} in slide {}: read_slides says those there are.", i + 1))
}
fn title(e: &mut Editor, i: usize, t: &str) -> R<()> {
    let mut o = e.outline(i);
    if o.title.is_none() {
        return Err("This slide has no title. Use insert_text_box, or a layout that has one.".into());
    }
    o.title = Some(t.lines().collect::<Vec<_>>().join(" "));
    e.set_outline(i, &o, false)
}
fn main_text(e: &mut Editor, i: usize, t: &str) -> R<()> {
    let mut o = e.outline(i);
    if o.body.is_none() {
        return Err("This slide has no place for a main text. Use insert_text_box, or a layout that has one.".into());
    }
    o.body = Some(points(t));
    e.set_outline(i, &o, false)
}
fn letters(a: &Json) -> R<Vec<TextFormat>> {
    let on = |k: &str| a.get(k).bool();
    let mut v = vec![];
    v.extend(on("bold").map(TextFormat::Bold));
    v.extend(on("italic").map(TextFormat::Italic));
    v.extend(on("underline").map(TextFormat::Underline));
    v.extend(a.get("size").num().map(|n| TextFormat::Size(n as f32)));
    v.extend(a.get("font").str().map(|f| TextFormat::Font(f.into())));
    v.extend(color(a, "color")?.map(TextFormat::Color));
    Ok(v)
}
/// The format of all the text of a shape.
fn dress(e: &mut Editor, i: usize, (id, body): (u32, u32), a: &Json) -> R<()> {
    let v = letters(a)?;
    let side = a.get("align").str().map(|s| match s {
        "center" => 1,
        "right" => 2,
        "justify" => 3,
        _ => 0,
    });
    let mut body = body;
    let end = e.text_end(i, body);
    for f in &v {
        body = e.format_value(i, id, body, BodyPos { p: 0, i: 0 }, end, f)?;
    }
    if let Some(s) = side {
        e.paragraphs(i, id, body, 0, end.p, ParaFormat::Align(s), &[])?;
    }
    Ok(())
}
fn write(e: &mut Editor, i: usize, (id, body): (u32, u32), t: &str) -> R<u32> {
    let end = e.text_end(i, body);
    e.write(i, id, body, BodyPos { p: 0, i: 0 }, end, t, &[]).map(|r| r.0)
}
fn describe(e: &mut Editor, i: usize, id: u32, title: Option<&str>, text: &str) -> R<()> {
    let mut v = e.labels(i, id).ok_or("There is no such shape.")?;
    if let Some(t) = title {
        v[1] = t.into();
    }
    v[2] = text.into();
    e.set_labels(i, id, &v)
}
fn cells(a: &Json) -> Vec<Vec<String>> {
    let text = |x: &Json| match x {
        Json::Null => String::new(),
        Json::Str(s) => s.clone(),
        x => x.text(),
    };
    grid(a, "rows").iter().map(|r| r.iter().map(text).collect()).collect()
}

pub fn one(o: &mut Open, name: &str, a: &Json, author: &str) -> R<Json> {
    let text = |k: &str| a.get(k).str().unwrap_or_default();
    if name == "add_slide" {
        let e = o.presentation()?;
        let n = e.num();
        let after = a.get("after").int().map_or(n, |x| x as usize);
        if after > n {
            return Err(format!("There is no slide {after}: there are {n}."));
        }
        let names = e.layouts();
        let layout = match a.get("layout").str() {
            None => e.content_layout(),
            Some(l) => names.iter().position(|x| x.eq_ignore_ascii_case(l.trim())).ok_or_else(|| format!("There is no layout \"{}\". There are: {}.", short(l), names.join(", ")))?,
        };
        let i = e.new_slide(after.checked_sub(1), layout)?;
        if !a.get("title").is_null() {
            title(e, i, text("title"))?;
        }
        if !a.get("text").is_null() {
            main_text(e, i, text("text"))?;
        }
        if !a.get("notes").is_null() {
            e.set_notes(i, text("notes"))?;
        }
        return Ok(object! {"slide": i + 1});
    }
    if name == "replace_text" {
        let on = |k: &str| a.get(k).bool().unwrap_or(false);
        let how = search::Options { caps: on("match_case"), word: on("whole_word"), regex: on("regex"), ..Default::default() };
        if text("find").is_empty() {
            return Err("find is empty.".into());
        }
        let p = Pattern::new(text("find"), how).map_err(|_| "The regular expression is not valid.")?;
        let e = o.presentation()?;
        let v = e.find_pattern(&p);
        let n = e.replace_pattern(&v, &p, text("replace"))?;
        return if n == 0 { Err(format!("\"{}\" was not found.", short(text("find")))) } else { Ok(object! {"replaced": n}) };
    }
    let i = slide(o.presentation()?, a, "slide")?;
    let to = sized(bbox(a))?;
    let new = match name {
        "insert_image" => {
            let p = o.picture(text("image"))?;
            let (w, h) = p.size;
            // Those without vectors are what this one takes.
            o.put(i, to, Fit::pixels(w, h), |e, i, _| e.insert_image(i, p.bytes, p.ext, w, h))?
        }
        "insert_table" => {
            let v = cells(a);
            let wide = v.iter().map(Vec::len).max().unwrap_or(1);
            let accent = o.accent(i)?;
            let one = |k: usize, t: String| NewCell { text: t, bold: k == 0, color: (k == 0).then_some(0xFFFFFF), fill: (k == 0).then_some(accent), align: "l", span: (1, 1), ..Default::default() };
            let rows: Vec<Vec<NewCell>> = v.into_iter().enumerate().map(|(k, mut r)| {
                r.resize(wide, String::new());
                r.into_iter().map(|t| one(k, t)).collect()
            }).collect();
            let high = rows.len() as f32 * ROW_HEIGHT;
            o.put(i, to, Fit::Width(high), |e, i, _| e.insert_cells(i, &rows))?
        }
        "insert_chart" => {
            let a = a.clone();
            let id = o.put(i, to, Fit::Fill, move |e, i, f| {
                let (g, book) = chart::made(&a, &e.chart_theme(i, f)?)?;
                e.insert_chart(i, &g, book, f)
            })?;
            id
        }
        "insert_text_box" => {
            let b = to.ok_or("It needs box.")?;
            let e = o.presentation()?;
            let id = e.insert_text_box(i, b)?;
            let at = body(o, i, &object! {"id": id as usize})?;
            let e = o.presentation()?;
            let now = write(e, i, at, text("text"))?;
            dress(e, i, (id, now), a)?;
            id
        }
        _ => 0,
    };
    if new > 0 {
        if let Some(t) = a.get("description").str() {
            describe(o.presentation()?, i, new, None, t)?;
        }
        return Ok(Json::Null);
    }
    match name {
        "duplicate_slide" => {
            let k = o.presentation()?.duplicate(i)?;
            return Ok(object! {"slide": k + 1});
        }
        "move_slide" => {
            let e = o.presentation()?;
            let to = slide(e, a, "to")?;
            e.move_slide(i, to)?;
        }
        "delete_slide" => {
            let e = o.presentation()?;
            if e.num() == 1 {
                return Err("It is the only slide.".into());
            }
            e.delete_slide(i)?;
        }
        "hide_slide" => o.presentation()?.hide(i, a.get("hidden").bool().unwrap_or(true))?,
        "set_title" => title(o.presentation()?, i, text("text"))?,
        "set_text" if a.get("id").is_null() => main_text(o.presentation()?, i, text("text"))?,
        "set_text" => {
            let at = body(o, i, a)?;
            let e = o.presentation()?;
            // The main text has levels, whoever says which one it is.
            if e.main_shape(i) == Some(at.0) {
                main_text(e, i, text("text"))?;
            } else {
                write(e, i, at, text("text"))?;
            }
        }
        "set_notes" => o.presentation()?.set_notes(i, text("text"))?,
        "set_cells" => {
            let id = shape(o, i, a)?;
            let k = |k: &str| a.get(k).int().unwrap_or(1).max(1) as usize - 1;
            let (row, col) = (k("row"), k("column"));
            let there = o.shapes(i)?.into_iter().find(|s| s.0 == id).map(|s| s.2).unwrap_or_default();
            if there.is_empty() {
                return Err("That shape is not a table.".into());
            }
            let v = cells(a);
            let mut new = HashMap::new();
            for (r, line) in v.iter().enumerate() {
                for (c, t) in line.iter().enumerate() {
                    let b = there.iter().find(|x| (x.0, x.1) == (row + r, col + c)).ok_or_else(|| format!("The table has no cell at row {} and column {}.", row + r + 1, col + c + 1))?;
                    new.insert(b.2, t.as_str());
                }
            }
            o.presentation()?.write_cells(i, id, &new)?;
        }
        "format_text" => {
            let at = body(o, i, a)?;
            if letters(a)?.is_empty() && a.get("align").is_null() {
                return Err("Say which format: bold, italic, underline, size, font, color or align.".into());
            }
            dress(o.presentation()?, i, at, a)?;
        }
        "set_box" => {
            let id = shape(o, i, a)?;
            o.presentation()?.set_boxes(i, &[(id, to.ok_or("It needs box.")?)])?;
        }
        "set_fill" => {
            let id = shape(o, i, a)?;
            let c = color(a, "color")?.flatten().map_or(FillLook::Nothing, FillLook::Solid);
            o.presentation()?.set_fill(i, &[id], &c, 0.)?;
        }
        "describe" => {
            let id = shape(o, i, a)?;
            describe(o.presentation()?, i, id, None, text("text"))?;
        }
        "delete_shape" => {
            let id = shape(o, i, a)?;
            o.presentation()?.delete_shapes(i, &[id])?;
        }
        "add_comment" => {
            o.presentation()?.add_comment(i, author, text("text"), (10., 10.))?;
        }
        _ => return Err("There is no such action.".into()),
    }
    Ok(Json::Null)
}

/// Fills in a new presentation: `# ` begins a slide with its title, `Notes:` its notes, and the rest are points.
pub fn from_outline(o: &mut Open, text: &str) -> R<()> {
    let mut all: Vec<(String, Vec<&str>, Vec<&str>)> = vec![];
    let mut notes = false;
    for l in text.lines() {
        if let Some(t) = l.strip_prefix("# ").or_else(|| l.strip_prefix("## ")) {
            all.push((t.trim().into(), vec![], vec![]));
            notes = false;
            continue;
        }
        if all.is_empty() {
            if l.trim().is_empty() {
                continue;
            }
            all.push(Default::default());
        }
        let Some(s) = all.last_mut() else { continue };
        if let Some(t) = l.strip_prefix("Notes:") {
            notes = true;
            s.2.push(t.trim());
        } else if notes {
            s.2.push(l);
        } else if !l.trim().is_empty() {
            s.1.push(l);
        }
    }
    if all.len() > 500 {
        return Err("At most 500 slides.".into());
    }
    let e = o.presentation()?;
    let content = e.content_layout();
    for (k, (t, body, notes)) in all.iter().enumerate() {
        // The first one is that of the title, if it has no more than a line under it.
        let i = if k == 0 && body.len() > 1 {
            let i = e.new_slide(Some(0), content)?;
            e.delete_slide(0)?;
            i - 1
        } else if k == 0 {
            0
        } else {
            e.new_slide(Some(k - 1), content)?
        };
        let mut x: OutlineSlide = e.outline(i);
        if x.title.is_some() {
            x.title = Some(t.clone());
        }
        if !body.is_empty() {
            x.body = Some(points(&body.join("\n")));
        }
        e.set_outline(i, &x, false)?;
        if !notes.is_empty() {
            e.set_notes(i, notes.join("\n").trim_end())?;
        }
    }
    Ok(())
}
