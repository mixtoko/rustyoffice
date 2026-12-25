//! Outline view: the title and main text of every slide as an editable list of lines. Enter in
//! a title starts a new slide, Tab and Shift+Tab change a line's level (a title demoted joins the
//! slide before; a first-level line promoted starts a new slide), and every change goes to the
//! slide at once, one undo step per slide while typing.
use super::more::Mode;
use super::*;
use presentation::edit::{OutlineSlide, MAX_OUTLINE_LEVEL};

pub(in crate::ui) mod parts;

const TITLE_SIZE: f32 = 17.;
const BODY_SIZE: f32 = 14.;
const LEFT: f32 = 64.;
const INDENT: f32 = 26.;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::ui) struct Line {
    pub slide: usize,
    /// The slide's title; otherwise a paragraph of its main text.
    pub title: bool,
    pub level: u8,
    pub text: String,
}
#[derive(Default)]
pub(in crate::ui) struct OutlineView {
    pub lines: Vec<Line>,
    /// Slide versions the lines come from.
    built: Vec<u64>,
    /// Slides with no title or no main text placeholder.
    no_title: Vec<bool>,
    no_body: Vec<bool>,
    /// Line and character of the cursor.
    pub cur: (usize, usize),
    /// The other end of what is chosen.
    anchor: Option<(usize, usize)>,
    scroll: f32,
    /// Top of each line as drawn, and the area.
    tops: Vec<(usize, f32, f32)>,
    area: Rect,
    /// Rows of each line, wrapped to the view, with the key of what they were wrapped for.
    rows: Vec<(u64, Vec<usize>)>,
}

impl OutlineView {
    /// Shows an empty first line in the main text of slide `s` if it has none, with the cursor.
    fn empty_line(&mut self, s: usize, level: u8) -> Option<usize> {
        if self.no_body.get(s).copied().unwrap_or(true) {
            return None;
        }
        let t = self.lines.iter().position(|l| l.slide == s && l.title)?;
        if !self.lines.get(t + 1).is_some_and(|l| l.slide == s) {
            self.lines.insert(t + 1, Line { slide: s, title: false, level, text: String::new() });
            self.cur = (t + 1, 0);
        }
        Some(t + 1)
    }
}

/// Distance between the rows of a wrapped line.
fn row_step(size: f32) -> f32 {
    size * 1.3
}
fn line_size(ln: &Line) -> f32 {
    if ln.title { TITLE_SIZE } else { BODY_SIZE }
}
/// Left edge of a line's text.
fn line_x(ln: &Line, x: f32) -> f32 {
    x + LEFT + if ln.title { 0. } else { INDENT * (ln.level as f32 + 1.) }
}
/// Height of a line with `rows` rows.
fn line_height(ln: &Line, rows: usize) -> f32 {
    let size = line_size(ln);
    let first = if ln.title { TITLE_SIZE * 1.9 } else { BODY_SIZE * 1.6 };
    first + rows.saturating_sub(1) as f32 * row_step(size)
}
/// Rows of every line for a view `w` wide; only lines that changed are wrapped again.
fn wrap_lines(o: &mut OutlineView, f: &mut Fonts, w: f32) {
    use std::hash::{Hash, Hasher};
    let normal = f.find("Carlito", false, false);
    let bold = f.find("Carlito", true, false);
    o.rows.resize_with(o.lines.len(), Default::default);
    for (ln, r) in o.lines.iter().zip(o.rows.iter_mut()) {
        let width = (w - (line_x(ln, 0.) + 16.)).max(40.);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&ln.text, ln.title, width.to_bits()).hash(&mut h);
        let key = h.finish();
        if r.0 != key || r.1.is_empty() {
            let face = if ln.title { &bold } else { &normal };
            *r = (key, super::wrap::wrap(f, face, &ln.text, width, line_size(ln)));
        }
    }
}
fn chars(s: &str) -> usize {
    s.chars().count()
}
fn byte(s: &str, c: usize) -> usize {
    s.char_indices().nth(c).map_or(s.len(), |x| x.0)
}

impl SlidesView {
    fn outline_ready(&mut self) {
        let Some(e) = self.editor.as_mut() else { return };
        let show = e.versions();
        let o = &mut self.extra.outline;
        if o.built == show {
            return;
        }
        // A body line being edited that is now empty is no paragraph of the file: it stays shown.
        let before = o.lines.get(o.cur.0).filter(|l| !l.title).map(|l| (l.slide, l.level));
        o.lines.clear();
        o.anchor = None;
        (o.no_title, o.no_body) = (vec![], vec![]);
        for k in 0..e.num() {
            let s = e.outline(k);
            o.no_title.push(s.title.is_none());
            o.no_body.push(s.body.is_none());
            o.lines.push(Line { slide: k, title: true, level: 0, text: s.title.unwrap_or_default() });
            for (level, text) in s.body.unwrap_or_default() {
                o.lines.push(Line { slide: k, title: false, level, text });
            }
        }
        o.built = show;
        if let Some((s, level)) = before {
            o.empty_line(s, level);
        }
        o.cur.0 = o.cur.0.min(o.lines.len().saturating_sub(1));
        o.cur.1 = o.cur.1.min(o.lines.get(o.cur.0).map_or(0, |l| chars(&l.text)));
    }
    /// The lines of one slide as its outline.
    fn outline_of(&self, k: usize) -> OutlineSlide {
        let o = &self.extra.outline;
        let v: Vec<&Line> = o.lines.iter().filter(|l| l.slide == k).collect();
        OutlineSlide {
            title: (!o.no_title.get(k).copied().unwrap_or(true)).then(|| v.iter().find(|l| l.title).map(|l| l.text.clone()).unwrap_or_default()),
            body: (!o.no_body.get(k).copied().unwrap_or(true)).then(|| v.iter().filter(|l| !l.title).map(|l| (l.level, l.text.clone())).collect()),
        }
    }
    /// Sends the lines of slide `k` to the editor.
    fn outline_commit(&mut self, k: usize, typing: bool) -> Result<(), String> {
        let o = self.outline_of(k);
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        if !typing {
            e.close_group();
        }
        e.set_outline(k, &o, typing)
    }
    pub(super) fn paint_outline(&mut self, l: &mut Canvas, painter: &mut Painter, f: &mut Fonts, area: Rect, e: f32, t: &Theme) {
        self.outline_ready();
        let [x, y, w, h] = area;
        self.position = TextPos { panel: [x, y, 0., h], canvas: area, notes: [x, y + h, w, 0.], ox: x, oy: y, k: 0., mini: (0., 0.), step: 0. };
        l.rect(x * e, y * e, w * e, h * e, t.field);
        let normal = f.find("Carlito", false, false);
        let bold = f.find("Carlito", true, false);
        let o = &mut self.extra.outline;
        o.area = area;
        o.tops.clear();
        wrap_lines(o, f, w);
        let rows = std::mem::take(&mut o.rows);
        let height = |k: usize, l: &Line| line_height(l, rows[k].1.len());
        // The cursor's line in view.
        let mut yy = 16.;
        let mut ycur = (0., 0.);
        for (k, ln) in o.lines.iter().enumerate() {
            if ln.title && k > 0 {
                yy += 8.;
            }
            if k == o.cur.0 {
                ycur = (yy, height(k, ln));
            }
            yy += height(k, ln);
        }
        if ycur.0 - o.scroll < 0. {
            o.scroll = ycur.0 - 8.;
        } else if ycur.0 + ycur.1 - o.scroll > h {
            o.scroll = ycur.0 + ycur.1 - h + 8.;
        }
        o.scroll = o.scroll.clamp(0., (yy + 16. - h).max(0.));
        let mut cmds = vec![];
        let mut yy = y + 16. - o.scroll;
        for (k, ln) in o.lines.iter().enumerate() {
            if ln.title && k > 0 {
                yy += 8.;
            }
            let hl = height(k, ln);
            if yy > y + h {
                break;
            }
            let visible = yy + hl >= y;
            let (size, face) = if ln.title { (TITLE_SIZE, &bold) } else { (BODY_SIZE, &normal) };
            let x0 = line_x(ln, x);
            let base = yy + line_height(ln, 1) / 2. + size * 0.35;
            if visible {
                if ln.title {
                    let num = f.shape_text(&normal, &(ln.slide + 1).to_string());
                    cmds.push(Command::Text { x: x + 14., y: base, size: 12., color: t.muted, shape: num, rotation: 0. });
                    cmds.push(Command::Rect { x: x + 34., y: base - 11., w: 18., h: 12., color: t.line });
                } else {
                    let p = f.shape_text(&normal, "•");
                    cmds.push(Command::Text { x: x0 - 14., y: base, size, color: t.text, shape: p, rotation: 0. });
                }
                let empty = ln.title && ln.text.is_empty() && o.no_title.get(ln.slide).copied().unwrap_or(false);
                let starts = &rows[k].1;
                if let Some((from, to, on)) = o.chosen_of(k) {
                    for r in 0..starts.len() {
                        let (a, e) = super::wrap::row(&ln.text, starts, r);
                        let (from, to) = (from.clamp(a, e), to.clamp(a, e));
                        let left = f.shape_text(face, &ln.text[a..from]).width * size;
                        let wide = f.shape_text(face, &ln.text[from..to]).width * size + if on && r + 1 == starts.len() { 6. } else { 0. };
                        if wide > 0. {
                            cmds.push(Command::Overlay { x: x0 + left, y: base + r as f32 * row_step(size) - size * 0.95, w: wide, h: size * 1.25, color: t.accent, alpha: 0.3 });
                        }
                    }
                }
                if empty {
                    let shape = f.shape_text(face, crate::lang::tr("(sin título)"));
                    cmds.push(Command::Text { x: x0, y: base, size, color: t.muted, shape, rotation: 0. });
                }
                for r in 0..starts.len() {
                    let b = base + r as f32 * row_step(size);
                    if empty || b - size > y + h {
                        break;
                    }
                    if b + size < y {
                        continue;
                    }
                    let (a, e) = super::wrap::row(&ln.text, starts, r);
                    let shape = f.shape_text(face, &ln.text[a..e]);
                    cmds.push(Command::Text { x: x0, y: b, size, color: t.text, shape, rotation: 0. });
                }
                if k == o.cur.0 {
                    let i = byte(&ln.text, o.cur.1);
                    let r = super::wrap::row_of(starts, i);
                    let (a, e) = super::wrap::row(&ln.text, starts, r);
                    let before = f.shape_text(face, &ln.text[a..i.clamp(a, e)]);
                    let b = base + r as f32 * row_step(size);
                    cmds.push(Command::Rect { x: x0 + before.width * size, y: b - size * 0.9, w: 1.5, h: size * 1.15, color: t.accent });
                }
            }
            o.tops.push((k, yy, hl));
            yy += hl;
        }
        o.rows = rows;
        l.push_clip(x * e, y * e, w * e, h * e);
        painter.paint(l, &cmds, e, 0., 0.);
        l.pop_clip();
    }
}

impl App {
    fn outline_view(&mut self) -> Option<&mut SlidesView> {
        self.slides().filter(|v| v.extra.mode == Mode::Outline)
    }
    /// The right button: the cursor goes there, and its level can be changed.
    pub(super) fn outline_context(&mut self, x: f32, y: f32) {
        let inside = self.outline_view().and_then(|v| v.extra.outline.range());
        let kept = self.outline_view().map(|v| (v.extra.outline.anchor, v.extra.outline.cur));
        self.outline_click(x, y, false, 1);
        // On what is chosen, it stays so.
        if let (Some((a, b)), Some(kept), Some(v)) = (inside, kept, self.outline_view()) {
            if (a..=b).contains(&v.extra.outline.cur) {
                (v.extra.outline.anchor, v.extra.outline.cur) = kept;
            }
        }
        self.menu_pos = (x, y);
        self.open_menu(x, y, App::outline_menu());
    }
    /// Click in the outline: the cursor goes there, choosing up to it (`choose`), a word or a line.
    pub(super) fn outline_click(&mut self, x: f32, y: f32, choose: bool, times: u32) -> Option<()> {
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        if v.extra.mode != Mode::Outline {
            return None;
        }
        let o = &mut v.extra.outline;
        let Some(&(k, _, _)) = o.tops.iter().find(|(_, t, h)| y >= *t && y < t + h).or(o.tops.last().filter(|(_, t, _)| y >= *t)) else { return Some(()) };
        let top = o.tops.iter().find(|t| t.0 == k).map_or(0., |t| t.1);
        let ln = &o.lines[k];
        let face = f.find("Carlito", ln.title, false);
        let size = line_size(ln);
        let x0 = line_x(ln, o.area[0]);
        // The row under the click, and the gap between characters nearest to it.
        let starts = o.rows.get(k).map(|r| r.1.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| vec![0]);
        let first = line_height(ln, 1);
        let r = if y < top + first { 0 } else { 1 + ((y - top - first) / row_step(size)).floor().max(0.) as usize };
        let (a, e) = super::wrap::row(&ln.text, &starts, r.min(starts.len() - 1));
        let i = a + f.shape_text(&face, &ln.text[a..e]).byte_at((x - x0) / size).min(e - a);
        let to = (k, chars(&ln.text[..i]));
        let (s, n) = (ln.slide, chars(&ln.text));
        o.go(to, choose);
        match times {
            2 => o.choose_word(),
            3.. => (o.anchor, o.cur) = (Some((k, 0)), (k, n)),
            _ => {}
        }
        v.current = s.min(v.num().saturating_sub(1));
        Some(())
    }
    pub(super) fn outline_wheel(&mut self, dy: f64) -> Option<()> {
        let v = self.outline_view()?;
        v.extra.outline.scroll = (v.extra.outline.scroll + dy as f32).max(0.);
        Some(())
    }
    /// A key in the outline; None if it is not shown.
    pub(super) fn outline_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<bool> {
        let v = self.outline_view()?;
        v.outline_ready();
        if v.extra.outline.lines.is_empty() {
            return Some(false);
        }
        let before = v.editor.as_ref().map(|e| e.versions());
        // Without letters chosen there is no other end.
        if v.extra.outline.range().is_none() {
            v.extra.outline.anchor = None;
        }
        let r = match self.outline_edit(k, m, text) {
            Ok(r) => r,
            Err(e) => {
                self.notify(e);
                true
            }
        };
        if let Some(v) = self.outline_view() {
            let o = &v.extra.outline;
            if let Some(ln) = o.lines.get(o.cur.0) {
                v.current = ln.slide.min(v.num().saturating_sub(1));
            }
        }
        // Text that no longer fits its place gets smaller, as when it is written in the slide.
        if let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            let i = v.current;
            if let Some(e) = v.editor.as_mut().filter(|e| Some(e.versions()) != before) {
                if let Some(b) = e.outline_shapes(i).1 {
                    let _ = e.refit(i, b, &mut self.fonts);
                }
            }
        }
        Some(r)
    }
    fn outline_edit(&mut self, k: Key, m: Mods, text: Option<&str>) -> Result<bool, String> {
        let Some(v) = self.outline_view() else { return Ok(false) };
        let o = &mut v.extra.outline;
        let (li, c) = o.cur;
        let ln = o.lines[li].clone();
        let n = chars(&ln.text);
        let nl = o.lines.len();
        let chosen = o.range();
        let page = o.tops.len().saturating_sub(2).max(1);
        let on = |o: &OutlineView, k: usize| (k, c.min(chars(&o.lines[k].text)));
        let to = match k {
            Key::Esc if chosen.is_some() => Some((li, c)),
            Key::Left | Key::Right if chosen.is_some() && !m.shift => chosen.map(|r| if k == Key::Left { r.0 } else { r.1 }),
            Key::Left if c > 0 => Some(if m.ctrl { o.word_beside(true) } else { (li, c - 1) }),
            Key::Left if li > 0 => Some((li - 1, chars(&o.lines[li - 1].text))),
            Key::Right if c < n => Some(if m.ctrl { o.word_beside(false) } else { (li, c + 1) }),
            Key::Right if li + 1 < nl => Some((li + 1, 0)),
            Key::Up if li > 0 => Some(on(o, li - 1)),
            Key::Down if li + 1 < nl => Some(on(o, li + 1)),
            Key::PageUp => Some(on(o, li.saturating_sub(page))),
            Key::PageDown => Some(on(o, (li + page).min(nl - 1))),
            Key::Home => Some(if m.ctrl { (0, 0) } else { (li, 0) }),
            Key::End => Some(if m.ctrl { (nl - 1, chars(&o.lines[nl - 1].text)) } else { (li, n) }),
            Key::Left | Key::Right | Key::Up | Key::Down => Some((li, c)),
            _ => None,
        };
        if let Some(to) = to {
            o.go(to, m.shift && k != Key::Esc);
            return Ok(true);
        }
        match k {
            Key::Esc => {
                v.extra.mode = Mode::Normal;
                return Ok(true);
            }
            Key::Tab if chosen.is_some_and(|(a, b)| a.0 < b.0) => return v.outline_shift(m.shift).map(|_| true),
            Key::Tab if m.shift => return self.outline_promote().map(|_| true),
            Key::Tab => return self.outline_demote().map(|_| true),
            Key::Enter => {
                self.outline_drop()?;
                return self.outline_enter().map(|_| true);
            }
            Key::Backspace | Key::Delete if chosen.is_some() => return self.outline_drop(),
            Key::Backspace | Key::Delete if m.ctrl && if k == Key::Backspace { c > 0 } else { c < n } => {
                let to = o.word_beside(k == Key::Backspace);
                o.go(to, true);
                return self.outline_drop();
            }
            Key::Backspace | Key::Delete => return self.outline_delete(k == Key::Backspace).map(|_| true),
            Key::Char(_) if !m.ctrl && !m.alt => {
                let s: String = text.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if s.is_empty() {
                    return Ok(false);
                }
                if chosen.is_some() {
                    return self.outline_over(&s);
                }
                if !v.outline_writable(li) {
                    return Err("esta diapositiva no tiene sitio para este texto".into());
                }
                let o = &mut v.extra.outline;
                let b = byte(&o.lines[li].text, c);
                o.lines[li].text.insert_str(b, &s);
                o.cur.1 += chars(&s);
                v.outline_commit(ln.slide, true)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl SlidesView {
    /// Whether the line's slide has a placeholder for it.
    fn outline_writable(&self, li: usize) -> bool {
        let o = &self.extra.outline;
        let Some(l) = o.lines.get(li) else { return false };
        !if l.title { o.no_title.get(l.slide) } else { o.no_body.get(l.slide) }.copied().unwrap_or(true)
    }
}

impl App {
    fn outline_enter(&mut self) -> Result<(), String> {
        let v = self.outline_view().ok_or("")?;
        let o = &mut v.extra.outline;
        let (li, c) = o.cur;
        let ln = o.lines[li].clone();
        let b = byte(&ln.text, c);
        let rest = ln.text[b..].to_string();
        if ln.title {
            // A new slide after this one, with the rest of the title.
            o.lines[li].text.truncate(b);
            let s = ln.slide;
            let before = v.outline_of(s);
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.close_group();
            // One undo step.
            let k = e.group(|e| {
                e.set_outline(s, &before, false)?;
                let k = e.new_slide(Some(s), e.content_layout())?;
                if !rest.is_empty() {
                    let mut x = e.outline(k);
                    x.title = x.title.map(|_| rest.clone());
                    e.set_outline(k, &x, false)?;
                }
                Ok(k)
            })?;
            v.outline_ready();
            let o = &mut v.extra.outline;
            o.cur = (o.lines.iter().position(|l| l.slide == k && l.title).unwrap_or(0), 0);
            return Ok(());
        }
        if !v.outline_writable(li) {
            return Ok(());
        }
        let o = &mut v.extra.outline;
        o.lines[li].text.truncate(b);
        o.lines.insert(li + 1, Line { text: rest, ..ln.clone() });
        o.cur = (li + 1, 0);
        v.outline_commit(ln.slide, false)
    }
    fn outline_delete(&mut self, back: bool) -> Result<(), String> {
        let v = self.outline_view().ok_or("")?;
        let o = &mut v.extra.outline;
        let (li, c) = o.cur;
        let ln = o.lines[li].clone();
        let n = chars(&ln.text);
        if !v.outline_writable(li) {
            return Ok(());
        }
        let o = &mut v.extra.outline;
        if back && c > 0 {
            let (a, b) = (byte(&ln.text, c - 1), byte(&ln.text, c));
            o.lines[li].text.replace_range(a..b, "");
            o.cur.1 -= 1;
            return v.outline_commit(ln.slide, true);
        }
        if !back && c < n {
            let (a, b) = (byte(&ln.text, c), byte(&ln.text, c + 1));
            o.lines[li].text.replace_range(a..b, "");
            return v.outline_commit(ln.slide, true);
        }
        // At a line's edge: it joins the one before (or the next one joins it), in the same slide.
        let (de, a) = if back { (li, li.wrapping_sub(1)) } else { (li + 1, li) };
        let (Some(x), Some(y)) = (o.lines.get(de).cloned(), o.lines.get(a).cloned()) else { return Ok(()) };
        if x.title || x.slide != y.slide {
            return Ok(());
        }
        let len = chars(&y.text);
        o.lines[a].text.push_str(&x.text);
        o.lines.remove(de);
        o.cur = (a, len);
        v.outline_commit(x.slide, false)
    }
    /// Tab: a paragraph one level deeper; a title becomes the last paragraph of the slide before.
    fn outline_demote(&mut self) -> Result<(), String> {
        let v = self.outline_view().ok_or("")?;
        let o = &mut v.extra.outline;
        let li = o.cur.0;
        let ln = o.lines[li].clone();
        if !ln.title {
            if ln.level < MAX_OUTLINE_LEVEL && v.outline_writable(li) {
                v.extra.outline.lines[li].level += 1;
                v.outline_commit(ln.slide, false)?;
            }
            return Ok(());
        }
        let s = ln.slide;
        let only = !o.lines.iter().any(|l| l.slide == s && !l.title && !l.text.is_empty());
        if s == 0 || !only || o.no_body.get(s - 1).copied().unwrap_or(true) {
            return Err("solo un título sin texto puede pasar a la diapositiva anterior".into());
        }
        let e = v.editor.as_mut().ok_or("no se puede editar")?;
        e.close_group();
        let mut prev = e.outline(s - 1);
        let k = prev.body.as_ref().map_or(0, |b| b.len());
        prev.body.get_or_insert_with(Vec::new).push((0, ln.text.clone()));
        e.group(|e| {
            e.set_outline(s - 1, &prev, false)?;
            e.delete_slide(s)
        })?;
        v.outline_ready();
        let o = &mut v.extra.outline;
        let t = o.lines.iter().position(|l| l.slide == s - 1 && l.title).unwrap_or(0);
        if ln.text.is_empty() && k == 0 {
            o.empty_line(s - 1, 0);
        }
        let i = (t + 1 + k).min(o.lines.len() - 1);
        o.cur = (i, o.cur.1.min(chars(&o.lines[i].text)));
        Ok(())
    }
    /// Shift+Tab: a paragraph one level up; one at the first level starts a new slide with it as
    /// its title, taking the paragraphs after it.
    fn outline_promote(&mut self) -> Result<(), String> {
        let v = self.outline_view().ok_or("")?;
        let li = v.extra.outline.cur.0;
        let ln = v.extra.outline.lines[li].clone();
        if ln.title || !v.outline_writable(li) {
            return Ok(());
        }
        let o = &mut v.extra.outline;
        if ln.level > 0 {
            v.extra.outline.lines[li].level -= 1;
            return v.outline_commit(ln.slide, false);
        }
        let s = ln.slide;
        let rest: Vec<(u8, String)> = o.lines[li + 1..].iter().take_while(|l| l.slide == s).map(|l| (l.level, l.text.clone())).collect();
        let e = v.editor.as_mut().ok_or("no se puede editar")?;
        e.close_group();
        // Lines from `li` on were taken out of the slide above.
        let mut top = e.outline(s);
        if let Some(b) = top.body.as_mut() {
            let k = b.len().saturating_sub(rest.len() + 1);
            b.truncate(k);
        }
        let k = e.group(|e| {
            e.set_outline(s, &top, false)?;
            let k = e.new_slide(Some(s), e.content_layout())?;
            let mut x = e.outline(k);
            x.title = x.title.map(|_| ln.text.clone());
            if let Some(b) = x.body.as_mut() {
                *b = rest.clone();
            }
            e.set_outline(k, &x, false)?;
            Ok(k)
        })?;
        v.extra.outline.built.clear();
        v.outline_ready();
        let o = &mut v.extra.outline;
        o.cur = (o.lines.iter().position(|l| l.slide == k && l.title).unwrap_or(0), 0);
        Ok(())
    }
}

#[cfg(test)]
#[path = "outline_tests.rs"]
mod tests;
