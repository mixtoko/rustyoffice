//! Full paragraph format, column and section breaks, columns and first page.
use super::page_setup::SECTPR_ORDER;
use super::*;

/// What changes in some paragraphs; `None` is left as it is in each one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParaChange {
    pub align: Option<Align>,
    pub left: Option<f32>,
    /// Where the first line of a hanging paragraph starts, instead of `left`: here, or where each one has it.
    pub start: Option<Option<f32>>,
    pub right: Option<f32>,
    /// Negative if it is hanging.
    pub first_line: Option<f32>,
    pub before: Option<f32>,
    pub after: Option<f32>,
    pub line_spacing: Option<LineRule>,
    /// No space between paragraphs of the same style.
    pub contextual: Option<bool>,
    pub no_grid: Option<bool>,
    pub word_spaces: Option<Option<crate::WordSpaces>>,
    pub keep_next: Option<bool>,
    pub keep_lines: Option<bool>,
    pub page_break_before: Option<bool>,
    pub widow_control: Option<bool>,
    pub no_hyphenation: Option<bool>,
    pub outline: Option<Option<u8>>,
    pub borders: Option<Borders>,
    /// Those that were changed into `borders`: only what is not the same is, in each paragraph.
    pub borders_were: Option<Borders>,
    pub border_between: Option<Option<Side>>,
    pub border_shadow: Option<bool>,
    pub background: Option<Option<Color>>,
    /// The gradient over that colour, which is then the mean of its own.
    pub gradient: Option<Option<Arc<ooxml::shade::Gradient>>>,
    pub tabs: Option<Vec<TabStop>>,
    /// Those that were changed into `tabs`, as with the borders.
    pub tabs_were: Option<Vec<TabStop>>,
    /// Right to left (`w:bidi`).
    pub rtl: Option<bool>,
}

impl ParaChange {
    /// What has to change to go from one to the other.
    pub fn between(a: &PropP, b: &PropP) -> ParaChange {
        fn d<T: PartialEq + Clone>(a: &T, b: &T) -> Option<T> {
            (a != b).then(|| b.clone())
        }
        ParaChange {
            align: d(&a.align, &b.align),
            left: d(&a.left, &b.left),
            start: None,
            right: d(&a.right, &b.right),
            first_line: d(&a.first_line, &b.first_line),
            before: d(&a.before, &b.before),
            after: d(&a.after, &b.after),
            line_spacing: d(&a.line_spacing, &b.line_spacing),
            contextual: d(&a.contextual, &b.contextual),
            no_grid: d(&a.no_grid, &b.no_grid),
            word_spaces: d(&a.word_spaces, &b.word_spaces),
            keep_next: d(&a.keep_next, &b.keep_next),
            keep_lines: d(&a.keep_lines, &b.keep_lines),
            page_break_before: d(&a.page_break_before, &b.page_break_before),
            widow_control: d(&a.widow_control, &b.widow_control),
            no_hyphenation: d(&a.no_hyphenation, &b.no_hyphenation),
            outline: d(&a.outline, &b.outline),
            borders: d(&a.borders, &b.borders),
            borders_were: (a.borders != b.borders).then_some(a.borders),
            border_between: d(&a.border_between, &b.border_between),
            border_shadow: d(&a.border_shadow, &b.border_shadow),
            background: d(&a.background, &b.background),
            gradient: d(&a.gradient, &b.gradient),
            tabs: d(&a.tabs, &b.tabs),
            tabs_were: (a.tabs != b.tabs).then(|| a.tabs.clone()),
            rtl: d(&a.rtl, &b.rtl),
        }
    }
    pub fn is_empty(&self) -> bool {
        *self == ParaChange::default()
    }
    /// The left indent of a paragraph that is seen as `now`.
    fn left_of(&self, now: &PropP) -> Option<f32> {
        let hanging = |first: f32| -first.min(0.);
        let Some(start) = self.start else { return self.left };
        let start = start.unwrap_or(now.left - hanging(now.first_line));
        Some(start + hanging(self.first_line.unwrap_or(now.first_line))).filter(|v| *v != now.left)
    }
    /// The borders it leaves in a paragraph that has those.
    fn borders_of(&self, now: &Borders) -> Borders {
        let Some(to) = self.borders else { return *now };
        let Some(were) = self.borders_were else { return to };
        std::array::from_fn(|i| match (were[i], to[i], now[i]) {
            (a, b, n) if a == b => n,
            // A line that was there and is another one: only in those that have it, and only what changed.
            (Some(a), Some(b), n) => n.map(|n| Side {
                thickness: if a.thickness == b.thickness { n.thickness } else { b.thickness },
                color: if a.color == b.color { n.color } else { b.color },
                style: if a.style == b.style { n.style } else { b.style },
                space: if a.space == b.space { n.space } else { b.space },
            }),
            (_, b, _) => b,
        })
    }
    /// The tab stops it leaves in a paragraph that has those. With none left, they are taken away from all.
    fn tabs_of(&self, now: &[TabStop]) -> Option<Vec<TabStop>> {
        let to = self.tabs.as_ref()?;
        let Some(were) = self.tabs_were.as_ref().filter(|_| !to.is_empty()) else { return Some(to.clone()) };
        let at = |v: &[TabStop], t: &TabStop| v.iter().any(|x| (x.pos - t.pos).abs() < 0.5);
        let new: Vec<TabStop> = to.iter().filter(|t| !were.iter().any(|w| same_tab(w, t))).copied().collect();
        let mut v: Vec<TabStop> = now.iter().filter(|t| !at(&new, t) && (at(to, t) || !at(were, t))).copied().collect();
        v.extend(new);
        Some(v)
    }
}

fn tw(p: f32) -> String {
    ((p * 20.).round() as i32).to_string()
}
fn same_tab(a: &TabStop, b: &TabStop) -> bool {
    (a.pos - b.pos).abs() < 0.5 && a.kind == b.kind && a.decimal == b.decimal && a.leader == b.leader
}

impl Editor {
    /// Backspace at the start of an item: its number goes and the text stays where it is.
    pub(super) fn leave_list(&mut self, s: TextPos) -> R<Selection> {
        let left = self.paragraph(s.p).map_or(0., |p| p.prop.left);
        let line = self.whole_line(&self.line_of(s.p));
        self.as_one(|e| {
            e.paragraphs_with(line, &ParaFormat::List(None))?;
            if left > 0. {
                let d = ParaChange { left: Some(left), first_line: Some(0.), ..Default::default() };
                e.paragraphs_with(line, &ParaFormat::Change(Box::new(d)))?;
            }
            Ok((s, s))
        })
    }
    /// The same for all the items selected: what each one says goes on under the item above.
    pub fn without_number(&mut self, sel: Selection) -> R<Selection> {
        let items: Vec<u32> = self.spans(self.normalized(sel)).into_iter().filter(|p| self.paragraph(*p).is_some_and(|q| q.prop.num.is_some_and(|n| n.0 > 0))).collect();
        if items.is_empty() {
            return Err("el cursor no está en una lista".into());
        }
        self.as_one(|e| {
            for p in items {
                e.leave_list(TextPos { p, i: 0 })?;
            }
            Ok(sel)
        })
    }
    /// What Backspace takes away at the start of an indented paragraph, before joining it to the
    /// one above: the indent of its first line, and then that of all of it.
    pub(super) fn indent_to_lose(&self, p: u32) -> Option<ParaChange> {
        let q = &self.paragraph(p)?.prop;
        if q.first_line > 0.05 {
            return Some(ParaChange { first_line: Some(0.), ..Default::default() });
        }
        (q.left > 0.05).then(|| ParaChange { left: Some(0.), first_line: Some(0.), ..Default::default() })
    }
    /// Takes one of the elements of a `pPr` to change its attributes, or starts it.
    fn taken(&mut self, q: &mut Elem, n: &str) -> Elem {
        let e = q.child(n).cloned();
        q.remove(n);
        e.unwrap_or_else(|| self.e(n, &[]))
    }
    /// A side of a border. Of the one there was (`old`, seen as `was`), what does not change stays as
    /// it is written: it may be a line that this program does not know.
    pub(super) fn border(&mut self, name: &str, old: Option<&Elem>, was: Option<Side>, now: Side) -> Elem {
        let pre = self.pre.clone();
        let (mut x, was) = match (old, was) {
            (Some(o), Some(w)) => (self.tree.copy(o), Some(w)),
            _ => (self.e(name, &[]), None),
        };
        let set = |x: &mut Elem, k: &str, v: &str| x.set_attr(&format!("{pre}:{k}"), v);
        if was.is_none_or(|w| w.style != now.style) {
            set(&mut x, "val", match now.style {
                BorderStyle::Simple => "single",
                BorderStyle::Double => "double",
                BorderStyle::Points => "dotted",
                BorderStyle::Dashed => "dashed",
            });
        }
        // Another line with the same `sz` may be thicker: its width is written again.
        if was.is_none_or(|w| w.style != now.style || w.thickness != now.thickness) {
            set(&mut x, "sz", &((now.thickness * 8.).round() as i32).clamp(2, 96).to_string());
        }
        if was.is_none_or(|w| w.space != now.space) {
            set(&mut x, "space", &(now.space.round() as i32).clamp(0, 31).to_string());
        }
        if was.is_none_or(|w| w.color != now.color) {
            self.paint(&mut x, "color", Some(now.color));
        }
        x
    }
    /// The `jc` of that alignment.
    pub(super) fn aligned(&mut self, a: Align) -> Elem {
        let mut x = self.e("jc", &[("val", a.word())]);
        if a == Align::JustifiedCenter {
            x.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
            x.set_attr("ro:last", "center");
        }
        x
    }
    /// Writes a change in the properties of a paragraph (`pPr`); `now` is how it is seen.
    pub(super) fn change_ppr(&mut self, q: &mut Elem, d: &ParaChange, now: &PropP) {
        let pre = self.pre.clone();
        let a = |n: &str| format!("{pre}:{n}");
        let left = d.left_of(now);
        if left.is_some() || d.right.is_some() || d.first_line.is_some() {
            let mut x = self.taken(q, "ind");
            // Measures in characters would win over these.
            let set = |x: &mut Elem, names: &[&str], n: &str, v: f32| {
                names.iter().for_each(|n| x.remove_attr(n));
                x.set_attr(&a(n), &tw(v.clamp(-1500., 1500.)));
            };
            if let Some(v) = left {
                set(&mut x, &["start", "leftChars", "startChars"], "left", v);
            }
            if let Some(v) = d.right {
                set(&mut x, &["end", "rightChars", "endChars"], "right", v);
            }
            if let Some(v) = d.first_line {
                let old = ["firstLine", "firstLineChars", "hanging", "hangingChars"];
                set(&mut x, &old, if v < 0. { "hanging" } else { "firstLine" }, v.abs());
            }
            insert(q, x, PPR_ORDER);
        }
        if d.before.is_some() || d.after.is_some() || d.line_spacing.is_some() {
            let mut x = self.taken(q, "spacing");
            if let Some(v) = d.before {
                x.remove_attr("beforeAutospacing");
                x.remove_attr("beforeLines");
                x.set_attr(&a("before"), &tw(v.clamp(0., 1500.)));
            }
            if let Some(v) = d.after {
                x.remove_attr("afterAutospacing");
                x.remove_attr("afterLines");
                x.set_attr(&a("after"), &tw(v.clamp(0., 1500.)));
            }
            if let Some(v) = d.line_spacing {
                x.remove_attr("added");
                let (line, rule) = match v.as_multiple() {
                    LineRule::Multiple(m) => (((m.clamp(0.5, 10.) * 240.).round() as i32).to_string(), "auto"),
                    LineRule::Exact(p) => (tw(p.clamp(1., 1500.)), "exact"),
                    LineRule::AtLeast(p) => (tw(p.clamp(1., 1500.)), "atLeast"),
                    LineRule::Added(_) => ("240".into(), "auto"),
                };
                if let LineRule::Added(v) = v {
                    x.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                    x.set_attr("ro:added", &format!("{}/{line}", tw(v.clamp(0., 1500.))));
                }
                x.set_attr(&a("line"), &line);
                x.set_attr(&a("lineRule"), rule);
            }
            insert(q, x, PPR_ORDER);
        }
        if let Some(v) = d.align {
            q.remove("jc");
            let x = self.aligned(v);
            insert(q, x, PPR_ORDER);
        }
        if let Some(v) = d.word_spaces {
            q.remove("spaces");
            if let Some(v) = v {
                let mut x = self.tree.new("ro:spaces");
                x.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                for (k, v) in [("min", v.min), ("wanted", v.wanted), ("max", v.max)] {
                    x.set_attr(k, &v.to_string());
                }
                insert(q, x, PPR_ORDER);
            }
        }
        let marks = [
            ("contextualSpacing", d.contextual),
            ("snapToGrid", d.no_grid.map(|n| !n)),
            ("keepNext", d.keep_next),
            ("keepLines", d.keep_lines),
            ("pageBreakBefore", d.page_break_before),
            ("widowControl", d.widow_control),
            ("suppressAutoHyphens", d.no_hyphenation),
        ];
        for (n, v) in marks {
            let Some(v) = v else { continue };
            q.remove(n);
            // The style may say yes: a no is written too.
            let x = if v { self.e(n, &[]) } else { self.e(n, &[("val", "0")]) };
            insert(q, x, PPR_ORDER);
        }
        if let Some(v) = d.outline {
            q.remove("outlineLvl");
            // 9 is «body text».
            let x = self.e("outlineLvl", &[("val", &v.unwrap_or(9).min(9).to_string())]);
            insert(q, x, PPR_ORDER);
        }
        if d.borders.is_some() || d.border_between.is_some() || d.border_shadow.is_some() {
            let v = d.borders_of(&now.borders);
            let between = d.border_between.unwrap_or(now.border_between);
            let shadow = d.border_shadow.unwrap_or(now.border_shadow);
            let mut b = self.taken(q, "pBdr");
            let order = ["top", "left", "bottom", "right", "between", "bar"];
            for (n, new, was) in [("top", v[0], now.borders[0]), ("left", v[3], now.borders[3]), ("bottom", v[2], now.borders[2]), ("right", v[1], now.borders[1]), ("between", between, now.border_between)] {
                // One that does not change keeps whatever this program does not know of it.
                if new == was && (b.child(n).is_some() || new.is_none()) && (shadow == now.border_shadow || new.is_none() || n == "between") {
                    continue;
                }
                let mut x = match new {
                    None => self.e(n, &[("val", "nil")]),
                    Some(s) => self.border(n, b.child(n), was, s),
                };
                b.remove(n);
                // Without it, said so: the style may have it.
                if (shadow || now.border_shadow) && new.is_some() && n != "between" {
                    x.set_attr(&format!("{}:shadow", self.pre), if shadow { "1" } else { "0" });
                }
                insert(&mut b, x, &order);
            }
            if !b.children.is_empty() {
                insert(q, b, PPR_ORDER);
            }
        }
        if d.background.is_some() || d.gradient.is_some() {
            q.remove("shd");
            let gradient = d.gradient.clone().flatten();
            let color = gradient.as_ref().map(|g| g.mean()).or(d.background.unwrap_or(now.background));
            let mut x = self.shaded(color);
            if let Some(g) = gradient {
                x.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                x.set_attr("ro:gradient", &g.word());
            }
            insert(q, x, PPR_ORDER);
        }
        if let Some(v) = d.tabs_of(&now.tabs) {
            self.change_tabs(q, &v, &now.tabs);
        }
        if let Some(v) = d.rtl {
            q.remove("bidi");
            // The style may say right to left: a no is written too.
            let x = if v { self.e("bidi", &[]) } else { self.e("bidi", &[("val", "0")]) };
            insert(q, x, PPR_ORDER);
        }
    }
    /// Leaves a paragraph with exactly those tab stops, clearing the ones of its style that are
    /// not wanted. The ones that stay are not rewritten.
    pub(super) fn change_tabs(&mut self, q: &mut Elem, tabs: &[TabStop], now: &[TabStop]) {
        let mut tabs: Vec<TabStop> = tabs.iter().copied().filter(|t| (-1500. ..=1500.).contains(&t.pos)).collect();
        tabs.light_sort_by(|a, b| a.pos.total_cmp(&b.pos));
        tabs.dedup_by(|a, b| (a.pos - b.pos).abs() < 0.5);
        tabs.truncate(64);
        let old = q.child("tabs").cloned();
        q.remove("tabs");
        let at = |x: &Elem| x.attr("pos").and_then(|p| p.parse::<f32>().ok()).map(|p| p / 20.);
        let own = |pos: f32| old.iter().flat_map(|o| o.elems()).find(|x| !matches!(x.attr("val").as_deref(), Some("clear" | "bar")) && at(x).is_some_and(|p| (p - pos).abs() < 0.5));
        let mut v: Vec<(f32, Elem)> = vec![];
        for x in old.iter().flat_map(|o| o.elems()) {
            // Vertical bars, and stops of the style that were already cleared.
            let kept = match x.attr("val").as_deref() {
                Some("bar") => true,
                Some("clear") => at(x).is_some_and(|p| !tabs.iter().any(|t| (t.pos - p).abs() < 0.5)),
                _ => false,
            };
            if let (true, Some(p)) = (kept, at(x)) {
                v.push((p, x.clone()));
            }
        }
        for t in now.iter().filter(|t| !tabs.iter().any(|b| (t.pos - b.pos).abs() < 0.5)) {
            v.push((t.pos, self.e("tab", &[("val", "clear"), ("pos", &tw(t.pos))])));
        }
        for t in &tabs {
            if let Some(x) = own(t.pos).filter(|_| now.iter().any(|n| same_tab(n, t))) {
                v.push((t.pos, x.clone()));
                continue;
            }
            if now.iter().any(|n| same_tab(n, t)) {
                // From the style: nothing to write.
                continue;
            }
            let val = match (t.decimal, t.kind) {
                (true, _) => "decimal",
                (_, Align::Center) => "center",
                (_, Align::Right) => "right",
                _ => "left",
            };
            let mut x = self.e("tab", &[("val", val), ("pos", &tw(t.pos))]);
            let leader = match t.leader {
                Some('.') => Some("dot"),
                Some('-') => Some("hyphen"),
                Some('_') => Some("underscore"),
                Some('·') => Some("middleDot"),
                Some(c) => {
                    // Any other sign, for OpenDocument; declared here, so that it can go to any document.
                    x.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                    x.set_attr("ro:leader", &c.to_string());
                    None
                }
                None => None,
            };
            if let Some(l) = leader {
                x.set_attr(&format!("{}:leader", self.pre), l);
            }
            v.push((t.pos, x));
        }
        if v.is_empty() {
            return;
        }
        v.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut t = self.e("tabs", &[]);
        t.children = v.into_iter().map(|x| Child::E(x.1)).collect();
        insert(q, t, PPR_ORDER);
    }
    /// The paragraph dialog in one step: the format of the selected paragraphs and, if it is
    /// given, the drop cap of the one with the cursor (`Some(None)` takes it away).
    pub fn paragraph_format(&mut self, sel: Selection, d: &ParaChange, cap: Option<Option<DropCapSettings>>) -> R<Selection> {
        let mut s = sel;
        let first = self.undo_step_count();
        if let Some(cap) = cap {
            // First, because it is the one that may not be possible.
            let after = self.set_drop_cap(sel, cap)?;
            s = if sel.0.p == sel.1.p { after } else { (sel.0, after.1) };
        }
        if !d.is_empty() {
            let middle = self.undo_step_count();
            s = self.paragraphs_with(s, &ParaFormat::Change(Box::new(d.clone())))?;
            if middle != first && self.undo_step_count() != middle {
                self.merge_undo_steps();
            }
        }
        Ok(s)
    }
    /// Column break at the cursor.
    pub fn column_break(&mut self, sel: Selection) -> R<Selection> {
        if !self.in_body(sel.1.p) || self.in_table(sel.0.p) || self.in_table(sel.1.p) || self.typing_form(sel.1, true).is_some() {
            return self.write(sel, "\u{b}", &[]);
        }
        // It opens a paragraph: at the end of one, its mark would be an empty line on the next column.
        self.as_one(|e| {
            let s = if e.at_the_start(e.normalized(sel).0).i > 0 { e.split(sel)? } else { sel };
            e.write(s, "\u{b}", &[])
        })
    }
    /// Splits the document into a new section that starts on another page, with the same settings as the current one.
    pub fn section_break(&mut self, sel: Selection) -> R<Selection> {
        self.section_break_to(sel, crate::Start::Page)
    }
    /// The same, and where the new section starts.
    pub fn section_break_to(&mut self, sel: Selection, start: crate::Start) -> R<Selection> {
        if !self.in_body(sel.1.p) || self.in_table(sel.1.p) {
            return Err("el salto de sección va en el texto, fuera de tablas".into());
        }
        if self.named_section_at(sel.1.p).is_some() {
            return Err("dentro de una sección con nombre no cabe un salto de sección: ponlo antes o después".into());
        }
        self.as_one(|e| e.split_section(sel, start))
    }
    fn split_section(&mut self, sel: Selection, start: crate::Start) -> R<Selection> {
        let n = self.ids.len();
        // The break alone before a heading or an item of a list is neither, as with that of a page: it
        // would take a number.
        let alone = sel.0 == sel.1 && self.past_floats(sel.0, -1).i == 0 && sel.0.i < self.len(sel.0.p) && self.paragraph(sel.0.p).is_some_and(|p| p.prop.num.is_some() || p.prop.outline.is_some_and(|n| n < 9));
        let mut s = self.split(sel)?;
        // In an empty item of a list that only ends the list: with no new paragraph, the section would
        // end in one that was there.
        if sel.0 == sel.1 && self.ids.len() == n {
            s = self.split(s)?;
        }
        // The paragraph before the split closes a section with the properties of the current one.
        let before = self.story_neighbor(s.1.p, -1).ok_or("no se puede partir aquí")?;
        let sect_pr = self.section_xml(before)?;
        self.step(s, false, |e| {
            let (pp, i, mut x) = e.place(before)?;
            if alone {
                e.new_format(&mut x, None);
            }
            if x.child("pPr").is_none() {
                let q = e.e("pPr", &[]);
                x.children.insert(0, Child::E(q));
            }
            // It is still the section it was, with its headers and where it starts.
            let c = e.tree.copy(&sect_pr);
            if let Some(q) = x.child_mut("pPr") {
                q.remove("sectPr");
                insert(q, c, PPR_ORDER);
            }
            e.set_paragraph(pp, i, x);
            Ok(s)
        })?;
        // The new one follows it: its headers are those of the one before, and so are its page numbers.
        // It is recorded with the break: without it, this section is what it was.
        let told = self.unrecorded;
        let s = self.in_section(s, |e, x| {
            super::sections::goes_on(x);
            let name = match start {
                crate::Start::Page => "nextPage",
                crate::Start::Continuous => "continuous",
                crate::Start::EvenPage => "evenPage",
                crate::Start::OddPage => "oddPage",
            };
            // Without saying it, it starts in the next page.
            if x.child("type").and_then(|t| t.attr("val")).as_deref().unwrap_or("nextPage") != name {
                x.remove("type");
                let t = e.e("type", &[("val", name)]);
                insert(x, t, SECTPR_ORDER);
            }
            Ok(())
        })?;
        self.unrecorded = told;
        Ok(s)
    }
    /// The section definition of a paragraph.
    fn section_xml(&self, p: u32) -> R<Elem> {
        let c = self.tree.root.path(p).ok_or("no se encuentra el párrafo")?;
        let body = self.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
        let from = c.get(1).copied().unwrap_or(0);
        for h in body.children.iter().skip(from) {
            let Child::E(x) = h else { continue };
            if x.is("sectPr") {
                return Ok(x.clone());
            }
            if let Some(s) = x.child("pPr").and_then(|q| q.child("sectPr")) {
                return Ok(s.clone());
            }
        }
        Ok(self.tree.root.childless())
    }
    /// Text in columns: the selection, or without one the section at the cursor.
    pub fn columns(&mut self, sel: Selection, n: u8) -> R<Selection> {
        self.plain_columns(sel, n.clamp(1, 6))
    }
    /// First page with its own header and footer; when it is turned on, empty ones are created if there are none.
    pub fn title_page(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let s = self.doc.sections.get(self.section_of(sel.1.p)).ok_or("no hay sección")?;
        let missing: Vec<bool> = [false, true].into_iter().filter(|footer| on && (if *footer { &s.footers } else { &s.headers })[1].is_none()).collect();
        // As those of the other pages are, with their stops for the tab key.
        let at = (sel.1, sel.1);
        self.as_one(|e| {
            for footer in missing {
                e.set_header_text_of(at, footer, header_text::Pages::First, &header_text::HeaderText::default())?;
            }
            e.put_title_page(sel, on)
        })
    }
    fn put_title_page(&mut self, sel: Selection, on: bool) -> R<Selection> {
        self.in_section(sel, |e, s| {
            s.remove("titlePg");
            if on {
                let t = e.e("titlePg", &[]);
                insert(s, t, &["headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg"]);
            }
            Ok(())
        })
    }
    /// Merges the last two steps into one, to undo them together.
    /// Changes every time something undoable is done.
    pub fn undo_step_count(&self) -> u64 {
        self.next
    }
    pub fn merge_undo_steps(&mut self) {
        if self.done.len() < 2 {
            return;
        }
        let Some(u) = self.done.pop() else { return };
        if let Some(p) = self.done.last_mut() {
            p.changes.extend(u.changes);
            p.within.extend(u.within);
            p.touched.extend(u.touched);
            p.weight += u.weight;
            p.after = u.after;
            p.opened = false;
            p.id = u.id;
            p.gap = u.gap;
        }
    }
}
