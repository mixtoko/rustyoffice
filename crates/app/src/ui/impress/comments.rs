//! Comments on the slides: a mark where each one is, which opens it, and the list of all.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::objects::{obj, OpO};
use super::super::shared::threads::Place;
use super::*;
use presentation::edit::Comment;

const TEXT: u8 = 10;
const DELETE: u8 = 11;
const PREVIOUS: u8 = 12;
const NEXT: u8 = 13;
const LIST: u8 = 14;
const REPLY: u8 = 15;
const MARK: (f32, f32) = (26., 17.);

/// What the menu of a mark does with its comment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum CommentCmd {
    Reply,
    Edit,
    /// Or not any more, if it was.
    Resolve,
    Delete,
}
struct Note {
    slide: usize,
    /// Its place in the slide's list; a new one has none.
    k: Option<usize>,
    comment: Comment,
    count: usize,
    /// Whether it can be answered: in a drawing, the file could not say it.
    answers: bool,
}
struct Comments {
    /// Slide, place in it and what is shown.
    all: Vec<(usize, usize, String)>,
    selected: usize,
}
/// How it is said in the list of all of them.
fn said(i: usize, c: &Comment) -> String {
    let text: String = c.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
    // Some files do not say whose it is, as many PDF.
    let author = if c.author.trim().is_empty() { String::new() } else { format!("{}: ", c.author) };
    format!("{} · {}{author}{text}", i + 1, if c.reply { "↳ " } else { "" })
}
/// `2026-12-21T10:30:00.000` as a day and an hour.
fn when(d: &str) -> String {
    let (day, hour) = d.split_once('T').unwrap_or((d, ""));
    let v: Vec<&str> = day.split('-').collect();
    match v[..] {
        [y, m, d] => format!("{}/{}/{y} {}", d.trim_start_matches('0'), m.trim_start_matches('0'), hour.get(..5).unwrap_or("")).trim_end().to_string(),
        _ => day.to_string(),
    }
}

impl SlidesView {
    pub(in crate::ui) fn comments_of(&mut self, i: usize) -> Arc<Vec<Comment>> {
        match &mut self.editor {
            Some(e) => e.comments(i),
            None => self.read_comments.get(i).cloned().unwrap_or_default(),
        }
    }
    /// Where the marks of the slide in view are, on screen.
    fn comment_marks(&mut self) -> Vec<(usize, Rect)> {
        if self.in_master() {
            return vec![];
        }
        let c = self.comments_of(self.current);
        let (s, (w, h)) = (self.position, self.sizes());
        let mut stacked = 0;
        // The answers are in the conversation that the mark opens.
        c.iter()
            .enumerate()
            .filter(|c| !c.1.reply)
            .take(200)
            .map(|(k, c)| {
                let mut at = c.at;
                if let Gesture::Comment { k: g, d, .. } = self.gesture {
                    if g == k {
                        at = (at.0 + d.0, at.1 + d.1);
                    }
                }
                // Those of an object, and those that do not say where they are, one after another.
                let mut extra = 0.;
                if c.newer && c.at == (0., 0.) {
                    extra = stacked as f32 * (MARK.0 + 2.);
                    stacked += 1;
                }
                (k, [s.ox + at.0.clamp(0., w) * s.k + extra, s.oy + at.1.clamp(0., h) * s.k, MARK.0, MARK.1])
            })
            .collect()
    }
    /// Those of all the slides: each one with its slide, its place in it and what is shown of it.
    fn all_comments(&mut self) -> Vec<(usize, usize, String)> {
        let mut all = vec![];
        for i in 0..self.num() {
            for (k, c) in self.comments_of(i).iter().enumerate() {
                all.push((i, k, said(i, c)));
            }
        }
        all
    }
    pub(super) fn comment_at(&mut self, x: f32, y: f32) -> Option<usize> {
        self.comment_marks().into_iter().rev().find(|m| inside(m.1, x, y)).map(|m| m.0)
    }
    pub(super) fn comments_layer(&mut self, o: &mut Vec<Command>, f: &mut Fonts, t: &Theme) {
        let marks = self.comment_marks();
        if marks.is_empty() {
            return;
        }
        let list = self.comments_of(self.current);
        let face = f.find("Carlito", true, false);
        for (k, [x, y, w, h]) in marks {
            // A colour for each author, always the same; grey, those that are resolved.
            let color = if list[k].done { 0xC8C8C8 } else { [0xF2C94C, 0x9BD18B, 0x8EC5F0, 0xF0A8A0, 0xC9B1E8, 0xF5B971][list[k].author.bytes().map(|b| b as usize).sum::<usize>() % 6] };
            o.push(Command::Rect { x, y, w, h, color });
            o.extend(render::frame(x, y, w, h, 1., t.muted));
            let s: String = if list[k].initials.is_empty() { (k + 1).to_string() } else { list[k].initials.chars().take(3).collect() };
            let shape = f.shape_text(&face, &s);
            o.push(Command::Text { x: x + (w - shape.width * 11.) / 2., y: y + 12.5, size: 11., color: 0x202020, shape, rotation: 0. });
        }
    }
}

impl App {
    /// The dialog of a comment of the slide in view, or of a new one.
    pub(super) fn open_comment(&mut self, k: Option<usize>) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(fonts);
        let i = v.current;
        let list = v.comments_of(i);
        let comment = match k {
            Some(k) => match list.get(k) {
                // One of a conversation, with all that is said in it.
                Some(c) if c.newer || c.reply || list.get(k + 1).is_some_and(|c| c.reply) => {
                    let first = (0..=k).rev().find(|j| !list[*j].reply).unwrap_or(0);
                    return self.open_talk_on(Place::Slide(i, first), k - first);
                }
                Some(c) => c.clone(),
                None => return,
            },
            None => {
                // On the object chosen, or below the last one in the corner.
                let (w, h) = v.sizes();
                let id = v.text.as_ref().map(|t| t.shape).or(v.sel.first().copied());
                let mut at = id.and_then(|id| v.shape(id)).map_or((6., 6.), |f| (f.bbox[0].clamp(0., w - 20.), f.bbox[1].clamp(0., h - 20.)));
                while list.iter().any(|c| (c.at.0 - at.0).abs() < 12. && (c.at.1 - at.1).abs() < 12.) && at.1 < h - 30. {
                    at.1 += 24.;
                }
                let mut c = Comment::default();
                c.at = at;
                c
            }
        };
        let (text, answers) = (comment.text.clone(), !v.is_drawing());
        self.open_dialog(Box::new(Note { slide: i, k, comment, count: list.len(), answers }), vec![(TEXT, text)], TEXT);
        // The cursor goes after what is written, not over it.
        if let Some(c) = self.dialog.as_mut().and_then(|d| d.fields.get_mut(&TEXT)) {
            c.set(c.text.len(), false);
        }
    }
    /// The menu of the mark that is there, if there is one.
    pub(super) fn comment_menu(&mut self, x: f32, y: f32) -> bool {
        let Some(v) = self.slides() else { return false };
        let Some(k) = Some(v.position.canvas).filter(|c| inside(*c, x, y)).and_then(|_| v.comment_at(x, y)) else { return false };
        let (drawing, i) = (v.is_drawing(), v.current);
        let Some(c) = v.comments_of(i).get(k).cloned() else { return false };
        let of = |a: CommentCmd| obj(OpO::Comment(a, k as u16));
        let mut o = vec![];
        // As in its dialog: the file of a drawing could not say it.
        if !drawing {
            o.push(op("Responder…", "", of(CommentCmd::Reply)));
        }
        o.push(op("Editar…", "", of(CommentCmd::Edit)));
        if c.newer {
            o.push(op(if c.done { "Reabrir" } else { "Resolver" }, "", of(CommentCmd::Resolve)));
        }
        o.extend([rule(), op("Eliminar", "", of(CommentCmd::Delete))]);
        self.menu_pos = (x, y);
        self.open_menu(x, y, o);
        true
    }
    pub(super) fn comment_order(&mut self, a: CommentCmd, k: usize) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(i) = self.slides().map(|v| v.current) else { return };
        match a {
            CommentCmd::Reply => self.open_reply(Place::Slide(i, k)),
            CommentCmd::Edit => self.open_comment(Some(k)),
            CommentCmd::Resolve => self.resolve_talk(Place::Slide(i, k)),
            // With its answers, if it has some.
            CommentCmd::Delete => _ = self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.delete_comment(i, k)),
        }
    }
    pub(super) fn open_comments(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let all = v.all_comments();
        let selected = all.iter().position(|c| c.0 >= v.current).unwrap_or(0);
        self.open_dialog(Box::new(Comments { all, selected }), vec![], LIST);
    }
    pub(super) fn comment_release(&mut self, k: usize, d: (f32, f32)) {
        if d == (0., 0.) {
            return self.open_comment(Some(k));
        }
        self.with_slides(|v, _| {
            let i = v.current;
            let (w, h) = v.sizes();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let at = e.comments(i).get(k).map(|c| c.at).ok_or("ese comentario ya no está")?;
            e.move_comment(i, k, ((at.0 + d.0).clamp(0., w - 10.), (at.1 + d.1).clamp(0., h - 10.)))
        });
    }
}

impl Note {
    fn save(&self, app: &mut App, d: &Dialog) {
        let (i, k, text, at) = (self.slide, self.k, d.text(TEXT).trim().to_string(), self.comment.at);
        if text == self.comment.text.trim() || k.is_none() && text.is_empty() {
            return;
        }
        let author = crate::settings::user_name();
        app.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            match k {
                Some(k) => e.edit_comment(i, k, &text),
                None => e.add_comment(i, &author, &text, at).map(|_| ()),
            }
        });
    }
}
impl Content for Note {
    fn title(&self) -> String {
        if self.k.is_some() { "Comentario" } else { "Comentario nuevo" }.into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Aceptar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![];
        if self.k.is_some() {
            let said = [self.comment.author.trim().to_string(), when(&self.comment.date)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
            if !said.is_empty() {
                v.push(vec![Control::Muted(said)]);
            }
        }
        v.push(vec![Control::Lines { id: TEXT, width: 400., rows: 6 }]);
        let mut b = vec![];
        if self.k.is_some() && self.answers {
            b.push(Control::Button { id: REPLY, text: "Responder…".into() });
        }
        if self.k.is_some() {
            b.push(Control::Button { id: DELETE, text: "Eliminar".into() });
        }
        if self.k.is_some() && self.count > 1 {
            b.extend([Control::Button { id: PREVIOUS, text: "Anterior".into() }, Control::Button { id: NEXT, text: "Siguiente".into() }]);
        }
        if !b.is_empty() {
            v.push(b);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        let Some(k) = self.k else { return };
        match a {
            Act::Button(DELETE) => {
                let i = self.slide;
                app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.delete_comment(i, k));
                d.close = true;
            }
            Act::Button(REPLY) => {
                self.save(app, d);
                self.comment.text = d.text(TEXT).trim().to_string();
                app.open_reply(Place::Slide(self.slide, k));
                d.next = app.dialog.take().map(Box::new);
            }
            Act::Button(b @ (PREVIOUS | NEXT)) => {
                self.save(app, d);
                let k = (k + if b == NEXT { 1 } else { self.count - 1 }) % self.count.max(1);
                let i = self.slide;
                let Some(c) = app.slides().and_then(|v| v.comments_of(i).get(k).cloned()) else { return };
                d.set(TEXT, &c.text);
                (self.k, self.comment) = (Some(k), c);
            }
            _ => {}
        }
    }
    /// It was answered: now it is a conversation, that its mark opens.
    fn receive(&mut self, _: &mut App, d: &mut Dialog, _: Box<dyn std::any::Any>) {
        d.close = true;
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.save(app, d);
        Ok(())
    }
}
impl Content for Comments {
    fn title(&self) -> String {
        "Comentarios".into()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn button(&self) -> Option<&'static str> {
        // With none, the only thing to do is to write the first one.
        Some(if self.all.is_empty() { "Comentario nuevo…" } else { "Ir al comentario" })
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        if self.all.is_empty() {
            return vec![vec![Control::Muted("No hay comentarios".into())]];
        }
        vec![vec![Control::List { id: LIST, width: 520., rows: 12, options: self.all.iter().map(|c| c.2.clone()).collect(), selected: self.selected }], vec![Control::Button { id: DELETE, text: "Eliminar".into() }]]
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, k) => self.selected = k as usize,
            Act::Button(DELETE) => {
                let Some((i, k, _)) = self.all.get(self.selected).cloned() else { return };
                if app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.delete_comment(i, k)).is_some() {
                    // With its answers, if it starts a conversation.
                    self.all = app.slides().map(|v| v.all_comments()).unwrap_or_default();
                    self.selected = self.selected.min(self.all.len().saturating_sub(1));
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let Some((i, k, _)) = self.all.get(self.selected).cloned() else {
            app.open_comment(None);
            d.next = app.dialog.take().map(Box::new);
            return Ok(());
        };
        let Some(v) = app.slides() else { return Ok(()) };
        if v.extra.mode != Mode::Normal {
            v.exit_master();
            v.extra.mode = Mode::Normal;
        }
        v.extra.picked.clear();
        v.go_to(i)?;
        app.open_comment(Some(k));
        d.next = app.dialog.take().map(Box::new);
        Ok(())
    }
}
/// Entries of the insert menu.
pub(super) fn menu() -> [bar::Choice; 2] {
    [op("Comentario nuevo…", "Ctrl+Alt+C", obj(OpO::NewComment)), op("Comentarios…", "", obj(OpO::Comments))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn write_move_and_delete() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        for s in ["Falta la fuente", "Otro"] {
            if s == "Otro" {
                b.app.key(Key::Char('c'), Mods { ctrl: true, alt: true, shift: false }, None);
            } else {
                // The empty list leads to the first one.
                b.app.make(obj(OpO::Comments));
                b.app.dialog_action(Act::Accept);
            }
            b.app.dialog.as_mut().unwrap().set(TEXT, s);
            b.app.dialog_action(Act::Accept);
            b.paint();
        }
        let v = b.app.slides().unwrap();
        let m = v.comment_marks();
        assert_eq!(m.len(), 2);
        assert!(m[1].1[1] > m[0].1[1]);
        // Dragging the mark moves it; a plain click opens it.
        let (x, y) = (m[0].1[0] + 5., m[0].1[1] + 5.);
        b.app.move_to(x, y);
        b.app.press(x, y, Mods::default(), 1);
        b.app.move_to(x + 100., y + 50.);
        b.paint();
        b.app.release(x + 100., y + 50.);
        b.paint();
        let v = b.app.slides().unwrap();
        let k = v.position.k;
        let c = v.comments_of(0)[0].at;
        assert!((c.0 - 6. - 100. / k).abs() < 1.5 && (c.1 - 6. - 50. / k).abs() < 1.5, "{c:?}");
        b.click(x + 100., y + 50.);
        assert_eq!(b.app.dialog.as_ref().unwrap().text(TEXT), "Falta la fuente");
        b.app.dialog_action(Act::Button(NEXT));
        assert_eq!(b.app.dialog.as_ref().unwrap().text(TEXT), "Otro");
        b.app.dialog_action(Act::Button(DELETE));
        assert!(b.app.dialog.is_none());
        assert_eq!(b.app.slides().unwrap().comments_of(0).len(), 1);
        b.app.make(Action::Undo);
        assert_eq!(b.app.slides().unwrap().comments_of(0).len(), 2);
        // The list, from another slide.
        b.app.slides().unwrap().editor.as_mut().unwrap().new_slide(Some(0), 1).unwrap();
        b.app.slides().unwrap().go_to(1).unwrap();
        b.app.make(obj(OpO::Comments));
        b.paint();
        b.app.dialog_action(Act::Choose(LIST, 1));
        b.app.dialog_action(Act::Accept);
        assert_eq!(b.app.slides().unwrap().current, 0);
        assert_eq!(b.app.dialog.as_ref().unwrap().text(TEXT), "Otro");
    }
    #[test]
    fn one_written_here_is_answered() {
        use crate::ui::shared::threads::TEXT as SAID;
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        b.app.make(obj(OpO::NewComment));
        b.app.dialog.as_mut().unwrap().set(TEXT, "One");
        b.app.dialog_action(Act::Accept);
        b.app.open_comment(Some(0));
        b.app.dialog_action(Act::Button(REPLY));
        b.app.dialog.as_mut().unwrap().set(SAID, "Two");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let c = b.app.slides().unwrap().comments_of(0);
        assert_eq!(c.iter().map(|c| (c.text.as_str(), c.reply)).collect::<Vec<_>>(), [("One", false), ("Two", true)]);
        // Now it is all in one mark, that opens the conversation.
        assert_eq!(b.app.slides().unwrap().comment_marks().len(), 1);
        b.app.open_comment(Some(0));
        assert_eq!(b.app.dialog.as_ref().unwrap().text(SAID), "One");
    }
    /// The mark has its own menu, and not that of the slide or of the shape under it.
    #[test]
    fn the_right_button_on_a_mark() {
        use crate::ui::shared::threads::TEXT as SAID;
        for drawing in [false, true] {
            let mut b = Bench::new();
            if drawing { b.app.new_drawing() } else { b.app.new_presentation() }
            b.app.prepare_slides().unwrap();
            b.paint();
            b.app.make(obj(OpO::NewComment));
            b.app.dialog.as_mut().unwrap().set(TEXT, "One");
            b.app.dialog_action(Act::Accept);
            b.paint();
            let m = b.app.slides().unwrap().comment_marks()[0].1;
            let menu = |b: &mut Bench| {
                b.app.right_click(m[0] + 5., m[1] + 5.);
                match b.app.menu.take().map(|m| m.what) {
                    Some(bar::List::Options(v)) => v.into_iter().filter_map(|c| Some((c.text, c.order?))).collect::<Vec<_>>(),
                    _ => panic!("a menu"),
                }
            };
            let v = menu(&mut b);
            let of = |c| obj(OpO::Comment(c, 0));
            let want = [of(CommentCmd::Reply), of(CommentCmd::Edit), of(CommentCmd::Delete)];
            assert_eq!(v.iter().map(|c| c.1).collect::<Vec<_>>(), want[drawing as usize..]);
            if !drawing {
                b.app.make(of(CommentCmd::Reply));
                b.app.dialog.as_mut().unwrap().set(SAID, "Two");
                b.app.dialog_action(Act::Accept);
                assert_eq!(b.app.slides().unwrap().comments_of(0).len(), 2);
            }
            b.app.make(of(CommentCmd::Edit));
            assert!(b.app.dialog.take().is_some());
            b.app.make(of(CommentCmd::Delete));
            assert!(b.app.slides().unwrap().comments_of(0).is_empty(), "with its answers");
            b.app.make(Action::Undo);
            assert_eq!(b.app.slides().unwrap().comments_of(0).len(), 2 - drawing as usize);
            // Beside the mark, that of always.
            b.paint();
            b.app.right_click(m[0] + 200., m[1] + 60.);
            assert!(b.app.menu.is_some());
        }
    }
    #[test]
    fn a_conversation_of_a_slide() {
        // A presentation with the authors of the newer comments: what is written goes with them.
        let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let mut add = |part: &str, before: &str, what: &str| {
            let s = String::from_utf8(q.part(part).unwrap()).unwrap();
            q.set(part, s.replace(before, &format!("{what}{before}")).into_bytes());
        };
        add("ppt/_rels/presentation.xml.rels", "</Relationships>", "<Relationship Id=\"rId90\" Type=\"http://schemas.microsoft.com/office/2018/10/relationships/authors\" Target=\"authors.xml\"/>");
        add("[Content_Types].xml", "</Types>", "<Override PartName=\"/ppt/authors.xml\" ContentType=\"application/vnd.ms-powerpoint.authors+xml\"/>");
        q.set("ppt/authors.xml", b"<p188:authorLst xmlns:p188=\"http://schemas.microsoft.com/office/powerpoint/2018/8/main\"/>".to_vec());
        let e = Editor::new(q.write().unwrap()).unwrap();
        let mut b = Bench::new();
        b.app.add_tab("x".into(), View::Slides(Box::new(SlidesView::fresh(e))));
        b.app.prepare_slides().unwrap();
        b.paint();
        b.app.make(obj(OpO::NewComment));
        b.app.dialog.as_mut().unwrap().set(TEXT, "One");
        b.app.dialog_action(Act::Accept);
        b.paint();
        // The mark opens the conversation, where it is answered.
        let m = b.app.slides().unwrap().comment_marks()[0].1;
        b.click(m[0] + 5., m[1] + 5.);
        use crate::ui::shared::threads::{DONE as RESOLVE, REPLY, TEXT as SAID};
        b.app.dialog_action(Act::Button(REPLY));
        b.app.dialog.as_mut().unwrap().set(SAID, "Two");
        b.app.dialog_action(Act::Accept);
        b.app.dialog_action(Act::Button(RESOLVE));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        b.paint();
        let v = b.app.slides().unwrap();
        let c = v.comments_of(0);
        assert_eq!(c.iter().map(|c| (c.text.as_str(), c.reply, c.done)).collect::<Vec<_>>(), [("One", false, true), ("Two", true, false)]);
        assert_eq!(v.comment_marks().len(), 1);
        // Resolved, its menu opens it again.
        b.app.right_click(m[0] + 5., m[1] + 5.);
        let Some(bar::List::Options(o)) = b.app.menu.take().map(|m| m.what) else { panic!("a menu") };
        assert!(o.iter().any(|c| c.text == "Reabrir" && c.order == Some(obj(OpO::Comment(CommentCmd::Resolve, 0)))));
        b.app.make(obj(OpO::Comment(CommentCmd::Resolve, 0)));
        assert!(!b.app.slides().unwrap().comments_of(0)[0].done);
        b.app.make(Action::Undo);
        // From the list, the answer; and the one that starts it goes with it.
        b.app.make(obj(OpO::Comments));
        b.app.dialog_action(Act::Choose(LIST, 1));
        b.app.dialog_action(Act::Accept);
        assert_eq!(b.app.dialog.as_ref().unwrap().text(SAID), "Two");
        b.app.dialog_action(Act::Cancel);
        b.app.make(obj(OpO::Comments));
        b.app.dialog_action(Act::Choose(LIST, 0));
        b.app.dialog_action(Act::Button(DELETE));
        assert!(b.app.slides().unwrap().comments_of(0).is_empty());
    }
    #[test]
    fn one_without_an_author_has_no_colon_before() {
        let c = |author: &str, reply: bool| {
            let mut c = Comment::default();
            (c.author, c.text, c.reply) = (author.into(), "Look\nhere".into(), reply);
            c
        };
        assert_eq!([said(0, &c("", false)), said(0, &c("Ana", false)), said(1, &c(" ", true))], ["1 · Look here", "1 · Ana: Look here", "2 · ↳ Look here"]);
    }
    #[test]
    fn dates() {
        assert_eq!(when("2026-02-01T09:30:12.000"), "1/2/2026 09:30");
        assert_eq!(when(""), "");
    }
}
