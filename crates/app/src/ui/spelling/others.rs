//! Spelling in RustyCalc (cells, and the cell being edited) and RustyImpress (slide texts
//! and speaker notes): the right-click word, the F7 walk and the underlines of text fields.
use super::*;
use ::spreadsheet::Kind;
use presentation::edit::BodyPos;
use crate::ui::impress::SlidesView;
#[cfg(test)]
use crate::word_view::spelling::misspelling_spans;

impl App {
    /// Red wavy lines under the unknown words of a text field as it was drawn: the cell
    /// being edited (`notes` none) or the speaker notes of a slide.
    pub(in crate::ui) fn underline_field(&mut self, o: &mut Vec<Command>, text: &str, e: &bar::DrawnField, cur: Option<usize>, notes: Option<usize>) {
        if notes.is_none() && text.trim_start().starts_with(['=', '+', '-', '@']) {
            return;
        }
        let lang = self.chosen_lang().flatten();
        let langs = notes.and_then(|i| Some(self.slides()?.note_languages(i))).unwrap_or_default();
        let fields = &mut self.spell.fields;
        if fields.lang != lang {
            fields.lang = lang;
            fields.forget();
        }
        fields.start();
        let Some(m) = fields.marks_in(text, &langs) else { return };
        let k = &e.face;
        o.push(Command::Clip { x: e.bbox[0] - 1., y: e.bbox[1], w: e.bbox[2] + 2., h: e.bbox[3] });
        for &(a, b) in m.iter() {
            let (a, b) = (a as usize, b as usize);
            if cur.is_some_and(|c| a <= c && c <= b) {
                continue;
            }
            let (l, begin, end) = if e.wrap.is_empty() {
                (text[..a].matches('\n').count(), text[..a].rfind('\n').map_or(0, |i| i + 1), text[a..].find('\n').map_or(text.len(), |i| a + i))
            } else {
                crate::ui::impress::wrap::row_around(text, &e.wrap, a)
            };
            let b = b.min(end);
            let x = e.bbox[0] - e.dx;
            let (xa, xb) = match &e.rich {
                Some(r) => (x + r.x_in(l, a), x + r.x_in(l, b)),
                None => {
                    let shape = self.fonts.shape_line(k, &text[begin..end], None);
                    let x = x + bar::from_right(&shape, e.bbox[2], e.size);
                    (x + shape.x_of(a - begin) * e.size, x + shape.x_of(b - begin) * e.size)
                }
            };
            // Right to left, a word ends on its left.
            let (xa, xb) = (xa.min(xb), xa.max(xb));
            let base = e.y0 + l as f32 * e.step + (k.ascent + k.line_gap) * e.size;
            if base < e.bbox[1] || base - e.size > e.bbox[1] + e.bbox[3] {
                continue;
            }
            o.push(crate::word_view::spelling::wavy(xa, xb, base + e.size * 0.16, 1.));
            let place = match notes {
                Some(i) => Place::Notes { i, a, b },
                None => Place::TextField { a, b },
            };
            self.spell.seen.push(([xa, base - e.size, xb - xa, e.size * 1.3], place, text[a..b].to_string()));
        }
        o.push(Command::EndClip);
    }
    /// Right click on an underlined word of a text field: its menu, keeping the field open.
    pub(in crate::ui) fn field_word_menu(&mut self, x: f32, y: f32) -> bool {
        self.spell.seen.iter().any(|v| crate::inside(v.0, x, y)) && self.word_menu(x, y)
    }
    /// Unknown word under a point, in a workbook or a presentation.
    pub(super) fn other_word_at(&mut self, x: f32, y: f32) -> Option<(Place, String, String)> {
        let code = self.spell.fields.code();
        if let Some((_, d, w)) = self.spell.seen.iter().find(|v| crate::inside(v.0, x, y)) {
            let (d, w) = (d.clone(), w.clone());
            let code = match d {
                Place::Notes { i, a, .. } => {
                    let langs = self.slides().map_or(vec![], |v| v.note_languages(i));
                    self.spell.fields.code_at(a, &langs)
                }
                _ => code,
            };
            return Some((d, w, code));
        }
        let f = &mut self.fonts;
        match self.tabs.get_mut(self.current).map(|p| &mut p.view)? {
            View::Sheet(v) => {
                // What is over the cells is seen before them.
                if v.object_at(x, y).is_some() {
                    let (at, word) = v.wrong_word_at(x, y)?;
                    v.pick(vec![::spreadsheet::objects_many::Item::Object(at.object)]);
                    return Some((Place::Shape(at), word, v.spell.code()));
                }
                let s = *v.spell.seen.borrow().iter().find(|s| crate::inside(s.bbox, x, y))?;
                let h = v.sheet()?;
                let w = v.workbook.raw(&h, h.cell(s.row, s.col)?).get(s.a as usize..s.b as usize)?.to_string();
                v.go_to_cell(s.row, s.col);
                Some((Place::Cell { sheet: v.idx, f: s.row, c: s.col, a: s.a as usize, b: s.b as usize }, w, v.spell.code()))
            }
            View::Slides(v) => {
                let e = v.misspelling_at(x, y, f)?;
                let (w, lang) = (e.word.clone(), e.lang.clone());
                Some((Place::Slide { i: v.current, misspelling: e, pos: None }, w, lang))
            }
            _ => None,
        }
    }
    /// Changes a word in a cell, a text field, a slide or the notes.
    pub(super) fn change_other(&mut self, place: &Place, w: &str, fresh: &str) -> Result<(), String> {
        match place {
            Place::TextField { a, b } => {
                let is_editing = self.is_editing();
                let c = match self.tabs.get_mut(self.current) {
                    Some(p) if is_editing => p.cell.as_mut().map(|c| &mut c.field),
                    Some(p) => match &mut p.view {
                        View::Slides(v) => v.notes_field.as_mut(),
                        _ => None,
                    },
                    None => None,
                };
                let c = c.ok_or("ya no se está escribiendo")?;
                if c.text.get(*a..*b) != Some(w) {
                    return Err("el texto ha cambiado".into());
                }
                c.text.replace_range(*a..*b, fresh);
                c.set(a + fresh.len(), false);
                self.mark();
                Ok(())
            }
            Place::Cell { sheet, f, c, a, b } => {
                let (sheet, f, c, a, b) = (*sheet, *f, *c, *a, *b);
                let v = self.sheet_view().ok_or("no es una hoja")?;
                let h = v.workbook.sheets.get(sheet).cloned().ok_or("la hoja ya no está")?;
                let raw = h.cell(f, c).map(|x| v.workbook.raw(&h, x).to_string()).unwrap_or_default();
                if raw.get(a..b) != Some(w) {
                    return Err("la celda ha cambiado".into());
                }
                if super::super::arrays::filled(&h, f, c) {
                    return Err("la celda no se puede cambiar".into());
                }
                // What the cell editor would show: the same text, maybe with a mark before it.
                let mut new = v.workbook.edit_text(&h, f, c);
                let d = new.len().checked_sub(raw.len()).filter(|&d| new[d..] == raw).ok_or("la celda no se puede cambiar")?;
                new.replace_range(a + d..b + d, fresh);
                if self.edit(|e, v| e.correct(&mut v.workbook, sheet, f, c, new)).is_none() {
                    return Err("no se ha podido cambiar la celda".into());
                }
                self.mark();
                Ok(())
            }
            Place::Slide { i, misspelling, pos } => {
                self.prepare_slides()?;
                let v = self.slides_and_fonts().ok_or("no es una presentación")?;
                if v.0.current != *i {
                    v.0.go_to(*i)?;
                }
                let (id, body, a, b) = pos.or_else(|| v.0.locate(misspelling, v.1)).ok_or("el texto ha cambiado")?;
                let i = v.0.current;
                let e = v.0.editor.as_mut().ok_or("no se puede editar")?;
                if e.logical(i, body, a.p).get(a.i..b.i) != Some(w) {
                    return Err("el texto ha cambiado".into());
                }
                v.0.reach_shape(id, v.1)?;
                v.0.write_cell(id, body, b);
                let n = fresh.to_string();
                self.in_text(|e, i, t| {
                    e.close_group();
                    let (body, _) = e.write(i, t.shape, t.body, a, b, &n, &[])?;
                    e.close_group();
                    Ok((body, BodyPos { p: a.p, i: a.i + n.len() }))
                });
                Ok(())
            }
            Place::Notes { i, a, b } => {
                self.prepare_slides()?;
                let v = self.slides().ok_or("no es una presentación")?;
                v.change_notes(*i, *a, *b, w, fresh)?;
                self.mark();
                Ok(())
            }
            Place::Shape(x) => self.change_in_shape(x, w, fresh),
            Place::Word { .. } => Ok(()),
        }
    }
    /// The presentation and the fonts, both borrowed.
    pub(super) fn slides_and_fonts(&mut self) -> Option<(&mut SlidesView, &mut Fonts)> {
        let f = &mut self.fonts;
        match &mut self.tabs.get_mut(self.current)?.view {
            View::Slides(v) => Some((v, f)),
            _ => None,
        }
    }
    /// Where F7 starts: the active cell, or the slide in view.
    pub(super) fn other_start(&mut self) -> (usize, usize, usize) {
        match self.tabs.get(self.current).map(|p| &p.view) {
            Some(View::Sheet(v)) if v.is_writing() => v.writing_from().map_or((v.idx, 0, 0), |x| key(&Place::Shape(x))),
            Some(View::Sheet(v)) => v.selection().map_or((v.idx, 0, 0), |(_, (f, c))| (v.idx, (f as usize) << 16 | c as usize, 0)),
            Some(View::Slides(v)) => (v.current, 0, 0),
            _ => (0, 0, 0),
        }
    }
    /// Next unknown word from a place up to another; `Err` while a dictionary loads.
    pub(super) fn next_other(&mut self, from: (usize, usize, usize), until: Option<(usize, usize, usize)>) -> Result<Option<(Place, String, String)>, ()> {
        // The text that is being written is looked at as it is now.
        if !self.leave_shape_text() {
            return Ok(None);
        }
        let inside = |k: (usize, usize, usize)| k >= from && until.is_none_or(|h| k < h);
        let lang = self.chosen_lang().flatten();
        if self.spell.fields.lang != lang {
            self.spell.fields.lang = lang;
            self.spell.fields.forget();
        }
        let fields = &self.spell.fields;
        let f = &mut self.fonts;
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => {
                let end = until.map_or(v.workbook.sheets.len(), |h| (h.0 + 1).min(v.workbook.sheets.len()));
                for k in from.0..end {
                    let h = v.workbook.sheets[k].clone();
                    let f0 = if k != from.0 { 0 } else if from.1 >= SHAPES { u32::MAX } else { (from.1 >> 16) as u32 };
                    for fi in f0..=h.used.0 {
                        for c in h.row(fi) {
                            if c.formula || !matches!(c.kind, Kind::SharedStr | Kind::Inline) {
                                continue;
                            }
                            let key = (k, (fi as usize) << 16 | c.col as usize, 0);
                            if key.0 == from.0 && key.1 < from.1 {
                                continue;
                            }
                            if until.is_some_and(|h| (key.0, key.1) > (h.0, h.1)) {
                                return Ok(None);
                            }
                            let s = v.workbook.raw(&h, c);
                            if !s.chars().any(char::is_alphabetic) {
                                continue;
                            }
                            let (m, full) = fields.check(s).ok_or(())?;
                            if !full {
                                return Err(());
                            }
                            if let Some(&(a, b)) = m.iter().find(|x| inside((key.0, key.1, x.0 as usize))) {
                                let w = s[a as usize..b as usize].to_string();
                                return Ok(Some((Place::Cell { sheet: k, f: fi, c: c.col as u32, a: a as usize, b: b as usize }, w, fields.code())));
                            }
                        }
                    }
                    let first = if k == from.0 && from.1 >= SHAPES { (from.1 & !SHAPES) >> 16 } else { 0 };
                    if let Some((x, w)) = wrong_in_shapes(&h, k, first, fields, &inside)? {
                        return Ok(Some((Place::Shape(x), w, fields.code())));
                    }
                }
                Ok(None)
            }
            Some(View::Slides(v)) => {
                let end = until.map_or(v.num(), |h| (h.0 + 1).min(v.num()));
                for i in from.0..end {
                    let Some(g) = v.page(i, f) else { continue };
                    let Some(l) = v.misspellings.from_page(i, &g) else { return Ok(None) };
                    let found = l.iter().find(|e| inside((i, e.a.0, e.a.1))).cloned();
                    if !v.misspellings.full(i, &g) {
                        return Err(());
                    }
                    if let Some(e) = found {
                        let (w, lang) = (e.word.clone(), e.lang.clone());
                        return Ok(Some((Place::Slide { i, misspelling: e, pos: None }, w, lang)));
                    }
                    let s = v.notes_of(i);
                    if s.chars().any(char::is_alphabetic) {
                        let langs = v.note_languages(i);
                        let (m, full) = fields.check_in(&s, &langs).ok_or(())?;
                        if !full {
                            return Err(());
                        }
                        if let Some(&(a, b)) = m.iter().find(|x| inside((i, NOTES, x.0 as usize))) {
                            let w = s[a as usize..b as usize].to_string();
                            return Ok(Some((Place::Notes { i, a: a as usize, b: b as usize }, w, fields.code_at(a as usize, &langs))));
                        }
                    }
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }
    /// Shows the word chosen: its cell, its text or its notes.
    pub(super) fn select_other(&mut self, place: Place) -> Place {
        match place {
            Place::Cell { sheet, f, c, .. } => {
                if let Some(v) = self.sheet_view() {
                    if v.idx != sheet {
                        v.go_to_sheet(sheet);
                    }
                    v.go_to_cell(f, c);
                }
                place
            }
            Place::Slide { i, misspelling, .. } => {
                let _ = self.prepare_slides();
                let Some((v, f)) = self.slides_and_fonts() else { return Place::Slide { i, misspelling, pos: None } };
                if v.current != i && v.go_to(i).is_err() {
                    return Place::Slide { i, misspelling, pos: None };
                }
                let pos = v.locate(&misspelling, f);
                if let Some((id, body, a, b)) = pos {
                    v.write_cell(id, body, b);
                    if let Some(t) = &mut v.text {
                        (t.anchor, t.cur) = (a, b);
                    }
                }
                Place::Slide { i, misspelling, pos }
            }
            Place::Notes { i, a, b } => {
                if self.prepare_slides().is_err() {
                    return Place::Notes { i, a, b };
                }
                if let Some(v) = self.slides() {
                    if (v.current == i || v.go_to(i).is_ok()) && v.notes_field.is_none() {
                        v.leave_text();
                        v.sel.clear();
                        v.notes_field = Some(TextField::new(&v.notes_of(i)));
                    }
                    if let Some(c) = &mut v.notes_field {
                        c.set(a, false);
                        c.set(b, true);
                    }
                }
                Place::Notes { i, a, b }
            }
            Place::Shape(x) => {
                self.show_in_shape(&x);
                place
            }
            d => d,
        }
    }
    /// The word of the panel is still what is chosen.
    pub(super) fn other_selected(&mut self, place: &Place) -> bool {
        match (place, self.tabs.get(self.current)) {
            (Place::Cell { sheet, f, c, .. }, Some(p)) => {
                let View::Sheet(v) = &p.view else { return false };
                p.cell.is_none() && !v.is_writing() && v.idx == *sheet && v.selection().is_some_and(|s| s.1 == (*f, *c))
            }
            (Place::Shape(x), Some(p)) => matches!(&p.view, View::Sheet(v) if v.shows_in_shape(x)),
            (Place::Slide { i, pos: Some((id, _, a, b)), .. }, Some(p)) => {
                let View::Slides(v) = &p.view else { return false };
                v.current == *i && v.text.as_ref().is_some_and(|t| t.shape == *id && t.anchor == *a && t.cur == *b)
            }
            (Place::Notes { i, a, b }, Some(p)) => {
                let View::Slides(v) = &p.view else { return false };
                v.current == *i && v.notes_field.as_ref().is_some_and(|c| c.range() == (*a, *b))
            }
            _ => false,
        }
    }
}

/// The first unknown word of the shapes of a sheet, from an object on, that is in the place wanted.
fn wrong_in_shapes(h: &::spreadsheet::Sheet, sheet: usize, first: usize, fields: &SheetMisspellings, wanted: &dyn Fn((usize, usize, usize)) -> bool) -> Result<Option<(InShape, String)>, ()> {
    for (object, member, s) in ::spreadsheet::shape_words::with_words(h, first) {
        let Some(t) = s.text_written() else { continue };
        for (p, said) in ooxml::text_edit::said(&t.body).enumerate() {
            let (m, full) = fields.check(&said.text).ok_or(())?;
            if !full {
                return Err(());
            }
            let at = |i| BodyPos { p, i };
            let found = crate::sheet_view::writing::own_words(&m, &said).map(|(a, b)| InShape { sheet, object, member, a: at(a), b: at(b) }).find(|x| wanted(key(&Place::Shape(*x))));
            if let Some(x) = found {
                return Ok(Some((x, said.text[x.a.i..x.b.i].to_string())));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn bench() -> Bench {
        let b = Bench::new();
        b.app.spell.rev.lock().unwrap().with_dictionary("es-ES", crate::word_view::spelling::tests::dictionary());
        b
    }
    fn wait_sugg(b: &mut Bench) {
        while b.app.spell.word.as_ref().is_some_and(|p| p.sugg.is_none()) {
            b.wait_event();
        }
    }
    fn word(b: &Bench) -> Option<&str> {
        b.app.spell.word.as_ref().map(|p| p.word.as_str())
    }
    /// Chooses the suggestion `s` for the word of the menu or the panel.
    fn replace_with(b: &mut Bench, s: &str) {
        let i = b.app.spell.word.as_ref().and_then(|p| p.sugg.as_ref()).and_then(|v| v.iter().position(|x| x == s)).expect("sugerencia");
        b.action(Action::Spell(Oo::Change(i as u8)));
    }
    fn typed(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    fn value(b: &mut Bench, f: u32, c: u32) -> String {
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        h.cell(f, c).map(|x| v.workbook.raw(&h, x).to_string()).unwrap_or_default()
    }

    #[test]
    fn sheet_underlines_corrects_and_checks() {
        let mut b = bench();
        b.action(Action::New);
        // A month cut short, alone as a heading, is right without its full stop.
        for s in ["uno casaa", "=\"casaa\"", "123", "hola mundo", "Feb"] {
            b.app.start_cell(Some(s));
            b.key(Key::Enter, false);
        }
        b.paint();
        // Only the text cell with an unknown word, not the formula.
        let seen = b.app.sheet_view().unwrap().spell.seen.borrow().clone();
        assert_eq!(seen.iter().map(|v| (v.row, v.col, v.a, v.b)).collect::<Vec<_>>(), [(0, 0, 4, 9)]);
        let c = seen[0].bbox;
        b.app.right_click(c[0] + c[2] / 2., c[1] + c[3] / 2.);
        wait_sugg(&mut b);
        assert_eq!(word(&b), Some("casaa"));
        replace_with(&mut b, "casa");
        assert_eq!(value(&mut b, 0, 0), "uno casa");
        b.key(Key::Char('z'), true);
        assert_eq!(value(&mut b, 0, 0), "uno casaa");
        // F7 from a cell below goes round to the top.
        b.app.sheet_view().unwrap().go_to_cell(6, 0);
        b.key(Key::F7, false);
        wait_sugg(&mut b);
        assert_eq!(word(&b), Some("casaa"));
        assert_eq!(b.app.sheet_view().unwrap().selection().map(|s| s.1), Some((0, 0)));
        b.action(Action::Spell(Oo::Ignore));
        assert_eq!(b.app.spell.panel.as_ref().and_then(|p| p.message), Some(FINISHED));
        b.action(Action::Spell(Oo::Close));
        // The cell being edited: not the word still being typed.
        b.app.sheet_view().unwrap().go_to_cell(8, 0);
        b.app.start_cell(Some("c"));
        typed(&mut b, "amion dos camion");
        assert_eq!(b.app.spell.seen.iter().map(|v| v.2.as_str()).collect::<Vec<_>>(), ["camion"]);
        let c = b.app.spell.seen[0].0;
        b.app.right_click(c[0] + c[2] / 2., c[1] + c[3] / 2.);
        wait_sugg(&mut b);
        replace_with(&mut b, "camión");
        assert_eq!(b.app.tabs[b.app.current].cell.as_ref().map(|c| c.field.text.as_str()), Some("camión dos camion"));
    }

    #[test]
    fn slides_and_notes() {
        let mut b = bench();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        let v = b.app.slides().unwrap();
        let f = v.shapes()[0].clone();
        let c = v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
        b.click(c.0, c.1);
        typed(&mut b, "uno casaa dos");
        b.key(Key::Esc, false);
        b.paint();
        // Right click on the underlined word.
        let (v, fu) = b.app.slides_and_fonts().unwrap();
        let page_idx = v.edited_page(fu).unwrap();
        let e = v.misspellings.from_page(0, &page_idx).unwrap().to_vec();
        assert_eq!(e.iter().map(|e| e.word.as_str()).collect::<Vec<_>>(), ["casaa"]);
        let (q, x0, x1) = misspelling_spans(&page_idx, &e[0])[0];
        let p = v.to_screen(None, ((x0 + x1) / 2., page_idx.texts[q].y + page_idx.texts[q].h / 2.));
        // Its line goes under a shape put over it.
        let (v, fu) = b.app.slides_and_fonts().unwrap();
        v.editor.as_mut().unwrap().insert_shape(0, 0, f.bbox).unwrap();
        let page_idx = v.edited_page(fu).unwrap();
        let over = v.shapes().last().unwrap().commands;
        let o = v.underline(&page_idx, 1.);
        assert!(o.len() == 1 && o[0].1.len() == 1 && o[0].0 <= over.0 && over.1 > over.0, "{} {over:?}", o[0].0);
        v.editor.as_mut().unwrap().undo(false);
        b.paint();
        b.app.right_click(p.0, p.1);
        wait_sugg(&mut b);
        assert_eq!(word(&b), Some("casaa"));
        replace_with(&mut b, "casa");
        let text = |b: &mut Bench| {
            let v = b.app.slides().unwrap();
            let body = v.shape(f.id).and_then(|f| f.text.as_ref()).map(|t| t.body).unwrap();
            v.editor.as_mut().unwrap().logical(0, body, 0)
        };
        assert_eq!(text(&mut b), "uno casa dos");
        b.key(Key::Char('z'), true);
        assert_eq!(text(&mut b), "uno casaa dos");
        b.key(Key::Esc, false);
        // Speaker notes, underlined while written.
        let n = b.app.slides().unwrap().position.notes;
        b.click(n[0] + 30., n[1] + 20.);
        typed(&mut b, "camion y ");
        assert!(b.app.spell.seen.iter().any(|v| v.2 == "camion" && matches!(v.1, Place::Notes { i: 0, a: 0, b: 6 })));
        b.key(Key::Esc, false);
        // F7 goes through the slide text and then the notes.
        b.key(Key::F7, false);
        wait_sugg(&mut b);
        assert_eq!(word(&b), Some("casaa"));
        assert!(b.app.slides().unwrap().text.as_ref().is_some_and(|t| t.cur != t.anchor));
        b.action(Action::Spell(Oo::Ignore));
        wait_sugg(&mut b);
        assert_eq!(word(&b), Some("camion"));
        replace_with(&mut b, "camión");
        assert_eq!(b.app.slides().unwrap().notes_of(0), "camión y ");
        assert_eq!(b.app.spell.panel.as_ref().and_then(|p| p.message), Some(FINISHED));
    }
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod places_tests;
