//! Choosing, copying, cutting and pasting lines of the outline, and slides made from an outline
//! that comes as text: from the clipboard, or from a file.
use super::*;
use presentation::edit::Editor;
use std::path::Path;

/// A line with its depth: 0 is the title of a slide.
type Piece = (u8, String);
/// The title of a slide and its main text.
pub(in crate::ui) type Lines = (String, Vec<(u8, String)>);
/// Line and character.
type Spot = (usize, usize);

/// Slides an outline may leave in a presentation.
const MAX_SLIDES: usize = 1000;
const MAX_TEXT: u64 = 16 << 20;
const NO_ROOM: &str = "esta diapositiva no tiene sitio para este texto";

/// The bullet a line written by hand begins with, taken away.
fn without_bullet(s: &str) -> Option<&str> {
    let r = s.strip_prefix(['•', '◦', '▪', '·', '–', '-', '*', '+'])?;
    r.starts_with(char::is_whitespace).then(|| r.trim_start())
}
/// A heading of Markdown: how deep, and what it says.
fn heading(s: &str) -> Option<(usize, &str)> {
    let r = s.trim_start_matches('#');
    let n = s.len() - r.len();
    ((1..=6).contains(&n) && r.starts_with(' ')).then(|| (n, r.trim().trim_end_matches('#').trim_end()))
}
/// The lines of an outline written as text: what is further in, with tabs, spaces or a bullet, is
/// under what is before it. Headings of Markdown work too. The first level found is 0.
pub(super) fn pieces_of(s: &str) -> Vec<Piece> {
    let s = s.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let lines: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut ranks: Vec<usize> = lines.iter().filter_map(|l| heading(l)).map(|h| h.0).collect();
    let first = lines.first().and_then(|l| heading(l)).map(|h| h.0);
    ranks.sort_unstable();
    // One single heading over all the others is the title of the whole: a slide of its own.
    let top = match ranks[..] {
        [a, b, ..] if a < b && first == Some(a) => b,
        [a, ..] => a,
        [] => 0,
    };
    let indent = |l: &str| l.len() - l.trim_start().len();
    let only_tabs = ranks.is_empty() && lines.iter().all(|l| l[..indent(l)].chars().all(|c| c == '\t') && without_bullet(l.trim_start()).is_none());
    let (mut v, mut under, mut open): (Vec<(usize, String)>, usize, Vec<usize>) = (vec![], 0, vec![]);
    for l in &lines {
        let (depth, text) = if let Some((n, t)) = heading(l) {
            let d = n.saturating_sub(top);
            (under, open) = (d + 1, vec![]);
            (d, t)
        } else if only_tabs {
            (indent(l), l.trim())
        } else {
            let bare = without_bullet(l.trim());
            // A bullet is under the plain line it is aligned with.
            let w = l[..indent(l)].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum::<usize>() * 2 + bare.is_some() as usize;
            while open.last().is_some_and(|x| *x >= w) {
                open.pop();
            }
            open.push(w);
            (under + open.len() - 1, bare.unwrap_or(l.trim()))
        };
        let text: String = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            v.push((depth, text));
        }
    }
    let least = v.iter().map(|p| p.0).min().unwrap_or(0);
    v.into_iter().map(|(d, t)| ((d - least).min(MAX_OUTLINE_LEVEL as usize + 1) as u8, t)).collect()
}
/// Whether those lines have titles of slides, with text under them, and not only the points of one:
/// that is a list with bullets, or lines that are all as deep.
fn has_titles(s: &str, v: &[Piece]) -> bool {
    let first = s.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
    v.iter().any(|p| p.0 > 0) && !first.starts_with(char::is_whitespace) && without_bullet(first).is_none()
}
/// The slides of those lines.
fn slides_of(v: Vec<Piece>) -> Vec<Lines> {
    let mut slides: Vec<Lines> = vec![];
    for (d, s) in v {
        match (d.checked_sub(1), slides.last_mut()) {
            (Some(l), Some(slide)) => slide.1.push((l, s)),
            _ => slides.push((s, vec![])),
        }
    }
    slides
}
/// The outline in a file of text or in a document. `None` if it is of another kind.
pub(in crate::ui) fn read_outline(path: &Path) -> Option<Result<Vec<Lines>, String>> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let r = if matches!(ext.as_str(), "txt" | "text" | "md" | "markdown") {
        std::fs::metadata(path).map_err(ooxml::why_not_read).and_then(|m| {
            if m.len() > MAX_TEXT {
                return Err(crate::lang::tr("El archivo es demasiado grande").to_string());
            }
            let b = std::fs::read(path).map_err(ooxml::why_not_read)?;
            Ok(slides_of(pieces_of(&::document::plain::decode(&b))))
        })
    } else if class(path) == Class::Word {
        crate::formats::read(path).and_then(|x| Ok(crate::ui::outline_send::slides_of(&::document::edit::Editor::new(x.0)?).0))
    } else {
        return None;
    };
    Some(r)
}
/// Writes the title and text of a slide, which has to have a place for them, with letters as
/// small as it takes for them to fit.
fn fill(e: &mut Editor, f: &mut Fonts, i: usize, s: &Lines) -> Result<(), String> {
    let now = e.outline(i);
    let text = s.1.iter().any(|l| !l.1.is_empty());
    if now.title.is_none() && !s.0.is_empty() || now.body.is_none() && text {
        return Err(NO_ROOM.into());
    }
    e.set_outline(i, &OutlineSlide { title: now.title.map(|_| s.0.clone()), body: now.body.map(|_| s.1.clone()) }, false)?;
    if let (true, Some(b)) = (text, e.outline_shapes(i).1) {
        e.refit(i, b, f)?;
    }
    Ok(())
}
fn too_many(n: usize) -> Result<(), String> {
    if n > MAX_SLIDES { Err(trf!("una presentación admite hasta {} diapositivas desde un esquema", MAX_SLIDES)) } else { Ok(()) }
}
/// Slides with those lines, after slide `at`. In a presentation still empty they take the place of
/// the only slide it has. Returns the first one.
pub(in crate::ui) fn insert_outline(e: &mut Editor, f: &mut Fonts, at: usize, slides: &[Lines]) -> Result<usize, String> {
    too_many(e.num() + slides.len())?;
    let blank = e.num() == 1 && {
        let o = e.outline(0);
        e.is_untouched(0) && o.title.is_none_or(|t| t.is_empty()) && o.body.is_none_or(|b| b.is_empty())
    };
    let cover = blank && slides.first().is_some_and(|s| s.1.is_empty());
    let mut first = at + 1;
    e.all_or_nothing(|e| {
        let layout = e.content_layout();
        let mut last = at;
        for (k, s) in slides.iter().enumerate() {
            if k > 0 || !cover {
                last = e.new_slide(Some(last), layout)?;
            }
            fill(e, f, last, s)?;
        }
        if blank && !cover {
            e.delete_slide(0)?;
        }
        Ok(())
    })?;
    if blank {
        first = 0;
    }
    Ok(first)
}

impl OutlineView {
    /// What is chosen, from first to last.
    pub(super) fn range(&self) -> Option<(Spot, Spot)> {
        self.anchor.filter(|a| *a != self.cur).map(|a| (a.min(self.cur), a.max(self.cur)))
    }
    /// The bytes chosen of line `k`, and whether it goes on in the next one.
    pub(super) fn chosen_of(&self, k: usize) -> Option<(usize, usize, bool)> {
        let (a, b) = self.range().filter(|(a, b)| (a.0..=b.0).contains(&k))?;
        let s = &self.lines.get(k)?.text;
        Some((if k == a.0 { byte(s, a.1) } else { 0 }, if k == b.0 { byte(s, b.1) } else { s.len() }, k < b.0))
    }
    /// What is chosen as text, each line with a tab for each level.
    fn chosen_text(&self) -> Option<String> {
        let (a, b) = self.range()?;
        let v: Vec<String> = (a.0..=b.0)
            .filter_map(|k| {
                let (from, to, _) = self.chosen_of(k)?;
                let l = &self.lines[k];
                let depth = if l.title || a.0 == b.0 { 0 } else { l.level as usize + 1 };
                Some(format!("{}{}", "\t".repeat(depth), &l.text[from..to]))
            })
            .collect();
        Some(v.join("\n"))
    }
    /// The cursor to another place, choosing on the way or not.
    pub(super) fn go(&mut self, to: Spot, choose: bool) {
        self.anchor = choose.then(|| self.anchor.unwrap_or(self.cur));
        self.cur = to;
    }
    /// The word on that side of the cursor, in its line.
    pub(super) fn word_beside(&self, back: bool) -> Spot {
        let s = &self.lines[self.cur.0].text;
        let i = byte(s, self.cur.1);
        let mut c = TextField::at(s.clone(), i, i);
        c.key(if back { Key::Left } else { Key::Right }, Mods { ctrl: true, ..Default::default() }, None);
        (self.cur.0, chars(&s[..c.cur]))
    }
    pub(super) fn choose_word(&mut self) {
        let s = &self.lines[self.cur.0].text;
        let i = byte(s, self.cur.1);
        let mut c = TextField::at(s.clone(), i, i);
        if c.word() {
            let (a, b) = c.range();
            (self.anchor, self.cur) = (Some((self.cur.0, chars(&s[..a]))), (self.cur.0, chars(&s[..b])));
        }
    }
}

impl SlidesView {
    /// Puts lines in the place of what goes from `a` to `b`: the first one goes on in the line of
    /// `a`, and the others are as deep as they say under it. `whole`: the last one ends there, and
    /// what was after `b` goes in a line of its own. One undo step.
    pub(super) fn outline_replace(&mut self, f: &mut Fonts, (a, b): (Spot, Spot), pieces: &[Piece], whole: bool) -> Result<(), String> {
        if !self.outline_writable(a.0) {
            return Err(NO_ROOM.into());
        }
        let o = &self.extra.outline;
        let (first, last) = (&o.lines[a.0], &o.lines[b.0]);
        let (s0, s1) = (first.slide, last.slide);
        let depth = |l: &Line| if l.title { 0 } else { l.level + 1 };
        let base = depth(first);
        let mut all: Vec<Piece> = vec![(base, first.text[..byte(&first.text, a.1)].to_string())];
        for (k, (d, s)) in pieces.iter().enumerate() {
            match k {
                0 => all[0].1.push_str(s),
                _ => all.push((base + d, s.clone())),
            }
        }
        let (at, column) = (all.len() - 1, chars(&all[all.len() - 1].1));
        let rest = &last.text[byte(&last.text, b.1)..];
        if whole && !rest.is_empty() {
            all.push((depth(last), rest.to_string()));
        } else {
            all[at].1.push_str(rest);
        }
        all.extend(o.lines[b.0 + 1..].iter().take_while(|l| l.slide == s1).map(|l| (depth(l), l.text.clone())));
        // The slides of all that, with what the first one had before.
        let mut slides: Vec<Lines> = vec![Default::default()];
        for l in o.lines[..a.0].iter().rev().take_while(|l| l.slide == s0) {
            match l.title {
                true => slides[0].0 = l.text.clone(),
                false => slides[0].1.insert(0, (l.level, l.text.clone())),
            }
        }
        let mut place = (0, 0);
        for (k, (d, s)) in all.into_iter().enumerate() {
            let n = slides.len();
            match d.checked_sub(1) {
                Some(l) => slides[n - 1].1.push((l.min(MAX_OUTLINE_LEVEL), s)),
                None if k == 0 => slides[0].0 = s,
                None => slides.push((s, vec![])),
            }
            if k == at {
                place = (slides.len() - 1, if d == 0 { 0 } else { slides[slides.len() - 1].1.len() });
            }
        }
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        too_many(e.num() + slides.len() - (s1 - s0) - 1)?;
        e.close_group();
        e.all_or_nothing(|e| {
            let layout = e.content_layout();
            for k in (s0 + 1..=s1).rev() {
                e.delete_slide(k)?;
            }
            fill(e, f, s0, &slides[0])?;
            let mut last = s0;
            for s in &slides[1..] {
                last = e.new_slide(Some(last), layout)?;
                fill(e, f, last, s)?;
            }
            Ok(())
        })?;
        let level = place.1.checked_sub(1).and_then(|k| slides[place.0].1.get(k)).map_or(0, |l| l.0);
        self.extra.outline.built.clear();
        self.outline_ready();
        let o = &mut self.extra.outline;
        o.anchor = None;
        let s = s0 + place.0;
        let title = o.lines.iter().position(|l| l.slide == s && l.title).unwrap_or(0);
        o.cur = (title + place.1, column);
        if o.lines.get(o.cur.0).is_none_or(|l| l.slide != s) {
            o.cur = (title, 0);
            o.empty_line(s, level);
        }
        self.current = s.min(self.num().saturating_sub(1));
        Ok(())
    }
    /// Slides with those lines after slide `s`, with the cursor at the end of the last one.
    fn outline_after(&mut self, f: &mut Fonts, s: usize, slides: &[Lines]) -> Result<(), String> {
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        e.close_group();
        let last = insert_outline(e, f, s, slides)? + slides.len() - 1;
        self.extra.outline.built.clear();
        self.outline_ready();
        let o = &mut self.extra.outline;
        let k = o.lines.iter().rposition(|l| l.slide == last).unwrap_or(0);
        o.go((k, chars(&o.lines[k].text)), false);
        self.current = last;
        Ok(())
    }
    /// One level more or less for the lines chosen that are not titles.
    pub(super) fn outline_shift(&mut self, up: bool) -> Result<(), String> {
        let Some((a, b)) = self.extra.outline.range() else { return Ok(()) };
        let mut touched = vec![];
        for l in self.extra.outline.lines[a.0..=b.0].iter_mut().filter(|l| !l.title) {
            let to = if up { l.level.saturating_sub(1) } else { (l.level + 1).min(MAX_OUTLINE_LEVEL) };
            if to != l.level && !touched.contains(&l.slide) {
                touched.push(l.slide);
            }
            l.level = to;
        }
        if touched.is_empty() {
            return Err(crate::lang::tr("Entre lo elegido no hay líneas que puedan cambiar de nivel").into());
        }
        let now: Vec<(usize, OutlineSlide)> = touched.into_iter().map(|s| (s, self.outline_of(s))).collect();
        let kept = (self.extra.outline.anchor, self.extra.outline.cur);
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        let r = e.all_or_nothing(|e| now.iter().try_for_each(|(s, o)| e.set_outline(*s, o, false)));
        self.extra.outline.built.clear();
        self.outline_ready();
        (self.extra.outline.anchor, self.extra.outline.cur) = kept;
        r
    }
}

impl App {
    /// The outline and the fonts.
    fn outline_and_fonts(&mut self) -> Option<(&mut SlidesView, &mut Fonts)> {
        self.slides_view().filter(|(v, _)| v.extra.mode == Mode::Outline)
    }
    pub(in crate::ui) fn in_outline(&mut self) -> bool {
        self.outline_view().is_some()
    }
    /// Takes away what is chosen. False if there is nothing.
    pub(super) fn outline_drop(&mut self) -> Result<bool, String> {
        let Some((v, f)) = self.outline_and_fonts() else { return Ok(false) };
        let Some(r) = v.extra.outline.range() else { return Ok(false) };
        v.outline_replace(f, r, &[], false).map(|_| true)
    }
    /// Letters typed over what is chosen, in one undo step. False if there is nothing.
    pub(super) fn outline_over(&mut self, s: &str) -> Result<bool, String> {
        let Some((v, f)) = self.outline_and_fonts() else { return Ok(false) };
        let Some(r) = v.extra.outline.range() else { return Ok(false) };
        v.outline_replace(f, r, &[(0, s.to_string())], false).map(|_| true)
    }
    /// The orders of any text, here. `None` if it is another one.
    pub(in crate::ui) fn outline_cmd(&mut self, a: Action) -> Option<Option<WindowCommand>> {
        let v = self.outline_view()?;
        match a {
            Action::Copy | Action::Cut => {
                v.outline_ready();
                let s = v.extra.outline.chosen_text()?;
                if a == Action::Cut {
                    if let Err(e) = self.outline_drop() {
                        self.notify(e);
                        return Some(None);
                    }
                }
                Some(Some(WindowCommand::Copy(s)))
            }
            Action::All => {
                if v.editor.is_none() {
                    return None;
                }
                v.outline_ready();
                let o = &mut v.extra.outline;
                let end = o.lines.len().saturating_sub(1);
                (o.anchor, o.cur) = (Some((0, 0)), (end, o.lines.get(end).map_or(0, |l| chars(&l.text))));
                Some(None)
            }
            Action::Bold | Action::Italic | Action::Underline | Action::Strike | Action::ClearFormat | Action::Size(_) | Action::SetSize(_) | Action::Font(_) | Action::Color(..) => {
                self.notify("El esquema es solo texto: el formato se cambia en la vista Normal");
                Some(None)
            }
            _ => None,
        }
    }
    /// Text pasted in the outline: each line goes to its slide.
    pub(in crate::ui) fn outline_paste(&mut self, s: &str) {
        let pieces = pieces_of(s);
        if pieces.is_empty() {
            return;
        }
        let titles = has_titles(s, &pieces);
        // A piece of a line keeps its spaces.
        let pieces = if s.contains(['\n', '\r']) { pieces } else { vec![(0, s.replace(|c: char| c.is_control(), " "))] };
        let Some((v, f)) = self.outline_and_fonts() else { return };
        v.outline_ready();
        let o = &v.extra.outline;
        let r = o.range().unwrap_or((o.cur, o.cur));
        let Some(l) = o.lines.get(r.0 .0) else { return };
        // Whole slides do not go in the middle of another one, but after it. In an empty title or
        // before one, they begin there.
        let done = if titles && r.0 == r.1 && !(l.title && (r.0 .1 == 0 || l.text.is_empty())) {
            v.outline_after(f, l.slide, &slides_of(pieces))
        } else {
            v.outline_replace(f, r, &pieces, titles || s.ends_with(['\n', '\r']))
        };
        if let Err(e) = done {
            self.notify(e);
        }
    }
}

#[cfg(test)]
#[path = "../outline_parts_tests.rs"]
mod tests;
