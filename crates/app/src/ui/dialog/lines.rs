//! Fields of several lines in the dialogs: long ones go on in the next row.
use super::super::impress::wrap;
use super::*;

/// What is in sight of a field with more rows than it shows.
#[derive(Clone, Copy, Default)]
pub(super) struct Sight {
    /// First row.
    from: usize,
    /// Where the cursor was, and how long the text: when they change, the cursor is looked for.
    cur: usize,
    len: usize,
}

impl App {
    /// The field with its rows, those there is room for.
    pub(super) fn dialog_lines(&mut self, o: &mut Vec<Command>, d: &mut Dialog, id: u8, c: Rect, t: &Theme) {
        let focus = d.focus == id;
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.line }));
        let field = d.fields.entry(id).or_default();
        let bbox = [c[0] + 6., c[1] + 3., c[2] - 12., c[3] - 6.];
        let [x, y, w, h] = bbox;
        let face = self.fonts.find("Carlito", false, false);
        let step = face.height() * SIZE;
        let starts = wrap::wrap(&mut self.fonts, &face, &field.text, w, SIZE);
        let room = (h / step).floor().max(1.) as usize;
        let now = wrap::row_of(&starts, field.cur);
        let s = d.sights.entry(id).or_default();
        if (s.cur, s.len) != (field.cur, field.text.len()) {
            s.from = s.from.clamp((now + 1).saturating_sub(room), now);
            (s.cur, s.len) = (field.cur, field.text.len());
        }
        s.from = s.from.min(starts.len().saturating_sub(room));
        let y0 = y + 1. - s.from as f32 * step;
        let (a, b) = if focus { field.range() } else { (0, 0) };
        o.push(Command::Clip { x: x - 1., y, w: w + 2., h });
        for r in s.from..(s.from + room + 1).min(starts.len()) {
            let (p, q) = wrap::row(&field.text, &starts, r);
            let shape = self.fonts.shape_line(&face, &field.text[p..q], None);
            let left = x + bar::from_right(&shape, w, SIZE);
            let top = y0 + r as f32 * step;
            // A selected line break is seen too.
            let next = starts.get(r + 1).copied().unwrap_or(q);
            if a < b && a < next.max(q) && b > p {
                let mut mark = |from: f32, to: f32| o.push(Command::Overlay { x: left + from, y: top, w: to - from, h: step, color: t.accent, alpha: 0.3 });
                for (from, to) in shape.spans(a.clamp(p, q) - p, b.min(q) - p) {
                    mark(from * SIZE, to * SIZE);
                }
                if b > q {
                    let (from, to) = if shape.rtl { (-SIZE * 0.3, 0.) } else { (shape.width * SIZE, (shape.width + 0.3) * SIZE) };
                    mark(from, to);
                }
            }
            o.push(Command::Text { x: left, y: top + (face.ascent + face.line_gap) * SIZE, size: SIZE, color: t.text, shape, rotation: 0. });
        }
        if focus {
            let (p, q) = wrap::row(&field.text, &starts, now);
            // The spaces at the end of a row may go past it.
            let shape = self.fonts.shape_line(&face, &field.text[p..q], None);
            let xc = (shape.x_of(field.cur.min(q) - p) * SIZE + bar::from_right(&shape, w, SIZE)).min(w);
            let top = y0 + now as f32 * step;
            o.push(Command::Rect { x: x + xc, y: top, w: 1.3, h: step, color: t.text });
            self.compose.field = Some([x + xc, top.clamp(y, y + h), 1.3, step]);
            super::super::access::field(bbox, &field.text);
            self.drawn_fields.push((FieldId::Dialog(id), bar::DrawnField { bbox, dx: 0., y0, step, size: SIZE, face, wrap: starts, rich: None }));
        }
        o.push(Command::EndClip);
        self.areas.push((c, Action::TextField(FieldId::Dialog(id))));
    }
    /// The keys that move by the rows that are seen. Says whether it was one.
    pub(super) fn lines_key(&mut self, k: Key, m: Mods) -> bool {
        if m.ctrl || m.alt || !matches!(k, Key::Up | Key::Down | Key::Home | Key::End) {
            return false;
        }
        let Some(d) = self.dialog.as_mut() else { return false };
        let Some(e) = self.drawn_fields.iter().find(|e| e.0 == FieldId::Dialog(d.focus)).map(|e| &e.1) else { return false };
        let Some(field) = d.fields.get_mut(&d.focus) else { return false };
        // Drawn before the last key: the rows have to be those of this text.
        let starts = wrap::wrap(&mut self.fonts, &e.face, &field.text, e.bbox[2], e.size);
        let r = wrap::row_of(&starts, field.cur);
        let (a, b) = wrap::row(&field.text, &starts, r);
        let i = match k {
            Key::Home => a,
            // The end of a row that goes on is the beginning of the next one: before its last letter.
            Key::End if starts.get(r + 1) == Some(&b) => field.text[a..b].char_indices().last().map_or(b, |x| a + x.0),
            Key::End => b,
            Key::Up if r == 0 => 0,
            Key::Down if r + 1 == starts.len() => field.text.len(),
            _ => {
                let row = |f: &mut Fonts, s: &str| {
                    let s = f.shape_line(&e.face, s, None);
                    let left = bar::from_right(&s, e.bbox[2], e.size) / e.size;
                    (s, left)
                };
                let (now, left) = row(&mut self.fonts, &field.text[a..b]);
                let x = now.x_of(field.cur.min(b) - a) + left;
                let (p, q) = wrap::row(&field.text, &starts, if k == Key::Up { r - 1 } else { r + 1 });
                let goes_on = starts.contains(&q) && q > p;
                let (other, left) = row(&mut self.fonts, &field.text[p..q]);
                let i = p + other.byte_at(x - left).min(q - p);
                if goes_on && i == q { field.text[p..q].char_indices().last().map_or(q, |x| p + x.0) } else { i }
            }
        };
        field.set(i, m.shift);
        true
    }
    /// The same in a dialog that keeps its own fields (`Dialog::show`). Gives it back, and the field if it moved.
    pub(in super::super) fn lines_key_in(&mut self, mut shown: Box<Dialog>, id: u8, c: &TextField, k: Key, m: Mods) -> (Option<Box<Dialog>>, Option<TextField>) {
        shown.focus = id;
        shown.fields.insert(id, c.clone());
        let other = self.dialog.replace(*shown);
        let done = self.lines_key(k, m);
        let shown = std::mem::replace(&mut self.dialog, other).map(Box::new);
        let c = shown.as_ref().filter(|_| done).and_then(|s| s.fields.get(&id).cloned());
        (shown, c)
    }
    /// The wheel over one of these fields. Says whether it was.
    pub(super) fn lines_wheel(d: &mut Dialog, at: (f32, f32), dy: f64) -> bool {
        let Some(id) = d.order.iter().find(|x| x.1 == Kind::Lines && d.bboxes.get(&x.0).is_some_and(|c| inside(*c, at.0, at.1))).map(|x| x.0) else { return false };
        let s = d.sights.entry(id).or_default();
        let before = s.from;
        // Painting keeps it within what there is.
        s.from = (s.from as i64 + dy.signum() as i64 * 2).max(0) as usize;
        s.from != before
    }
}
