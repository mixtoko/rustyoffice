//! What is copied in a document with its drawings: whole, with their size, place, wrapping, name and
//! link, for this document, another one or another window; and for everybody else, what each could
//! take before (a chart, a picture, rich text).
use super::clip_io::{Image, Picture};
use super::*;
use crate::clip::{self, Render};
use crate::word_view::ObjectView;
use document::edit::{Carried, Clip, Editor};
use ooxml::Package;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

/// More than this does not go through the clipboard of the system: other windows would not read it.
const MAX_COPY: usize = 48 << 20;
/// What is copied with all it uses, for the other documents.
type Parts = Arc<Mutex<document::edit::Parts>>;
const MARK: &[u8] = b"RO-WRITER\0";
type Name = [u8; 16];
/// A millimetre, in points.
pub(super) const MM: f32 = 72. / 25.4;
/// Most drawings that are copied as shapes when they were chosen as text.
const MAX_PICTURES: usize = 200;
/// How far the line around a drawing is seen out of its box.
const EDGE: f32 = 3.;

/// One that no other copy has, of this window or of another one.
fn new_key() -> Name {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mut k = [0; 16];
    k[..4].copy_from_slice(&std::process::id().to_le_bytes());
    k[4..8].copy_from_slice(&COUNT.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    k[8..].copy_from_slice(&now.to_le_bytes());
    k
}

struct Out {
    key: Name,
    /// It stops inside its last paragraph.
    partial: bool,
    /// They are whole words of a paragraph.
    words: bool,
    /// `None` if they do not fit: it can only be pasted in this window.
    parts: Option<Parts>,
    /// What there is for those that do not understand this.
    others: Arc<dyn Render>,
}
impl Render for Out {
    fn formats(&self) -> Vec<&'static str> {
        let mut v = vec![clip::SHAPES];
        v.extend(self.others.formats().into_iter().filter(|m| *m != clip::SHAPES));
        v
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        if mime != clip::SHAPES {
            return self.others.render(mime);
        }
        let inner = if self.others.formats().contains(&mime) { self.others.render(mime).unwrap_or_default() } else { vec![] };
        // Only now, if anybody asks. Empty, it says that they are missing.
        let data = self.parts.as_ref().and_then(|p| p.lock().ok()?.whole().ok()?.write().ok()).filter(|b| b.len() <= MAX_COPY).unwrap_or_default();
        Some([MARK, &self.key, &[self.partial as u8 | (self.words as u8) << 1], &(inner.len() as u32).to_le_bytes(), &inner, &data].concat())
    }
}
struct Read<'a> {
    key: Name,
    partial: bool,
    words: bool,
    inner: &'a [u8],
    data: &'a [u8],
}
/// It may come from another program: nothing is taken for granted.
fn read(b: &[u8]) -> Option<Read<'_>> {
    let (key, b) = b.strip_prefix(MARK)?.split_first_chunk::<16>()?;
    let (&[partial], b) = b.split_first_chunk::<1>()?;
    let (n, b) = b.split_first_chunk::<4>()?;
    let (inner, data) = b.split_at_checked(u32::from_le_bytes(*n) as usize)?;
    Some(Read { key: *key, partial: partial & 1 != 0, words: partial & 2 != 0, inner, data })
}
/// What was copied in a document, and whether it stops inside its last paragraph.
pub(super) fn package(b: &[u8]) -> Option<(Package, bool)> {
    let r = read(b).filter(|r| !r.data.is_empty())?;
    Some((Package::from_bytes(r.data.to_vec()).ok()?, r.partial))
}
/// What a copy of a document has for the sheets and the slides, that only take some of it. Any other
/// is as it was.
pub(super) fn for_others(b: Vec<u8>) -> Option<Vec<u8>> {
    match read(&b) {
        Some(r) => (!r.inner.is_empty()).then(|| r.inner.to_vec()),
        None => Some(b),
    }
}

/// The last one copied here: pasted in the same document, nothing has to be brought.
pub(super) struct Copied {
    tab: u64,
    key: Name,
    clip: Arc<Clip>,
    parts: Option<Parts>,
    /// The parts that it names, in case the document has been read again.
    named: Vec<(String, u64)>,
}

impl App {
    pub(super) fn writer_editor<T>(&mut self, f: impl FnOnce(&mut Editor) -> T) -> Option<T> {
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        v.with_editor_mut(f)
    }
    /// Ctrl+C or Ctrl+X on what is chosen in RustyWriter (pictures, shapes, text boxes, groups…), not
    /// on the text. What cannot be taken is not cut, and it is said.
    pub(super) fn copy_writer_object(&mut self, cut: bool) -> Option<Option<WindowCommand>> {
        self.selected_object_id()?;
        if let Err(e) = if cut { self.prepare_word() } else { self.load_word() } {
            self.notify(e);
            return Some(None);
        }
        let chosen: Vec<(u32, [f32; 4])> = self.all_chosen().iter().map(|o| (o.id, o.bbox)).collect();
        // A picture alone is that one: it has not to be drawn.
        let drawn = if chosen.len() == 1 && self.selected_image().is_some() { &[][..] } else { &chosen[..] };
        let whole = self.writer_editor(|e| {
            let c = Arc::new(e.copy_objects(&chosen)?);
            Ok::<_, String>((e.carry(&c, drawn)?, e.named_in(&c), c))
        })?;
        let one = chosen.len() == 1;
        // As the chart, the object or the picture that it is.
        let known = if !one {
            None
        } else if let Some(o) = self.copy_word_object() {
            Some(o)
        } else if self.copy_writer_chart() {
            self.outgoing.take()
        } else {
            self.selected_image().map(|(b, _)| Arc::new(Image(Arc::new(b))) as Arc<dyn Render>)
        };
        // As shapes for the slides and the sheets, unless it is a chart or an object of its own, or
        // there is no room for its pictures twice.
        let picture = one && self.selected_image().is_some();
        let fits = whole.as_ref().is_ok_and(|w| w.0.size <= MAX_COPY / 2);
        let shapes = if fits && (known.is_none() || picture) { self.shapes_for_others(&chosen) } else { None };
        match whole {
            Ok((w, named, clip)) => {
                let others = known.or_else(|| Some(Arc::new(self.drawn_together(w.shown.as_ref()?, &chosen)?) as Arc<dyn Render>)).unwrap_or_else(|| Arc::new(Nothing));
                let others = match shapes {
                    Some(b) => Arc::new(clip::Both(Arc::new(clip::Ready(clip::SHAPES, Arc::new(b))), others)) as Arc<dyn Render>,
                    None => others,
                };
                self.keep_copy(clip, named, w, (true, false), others);
            }
            Err(e) if cut || known.is_none() => {
                self.notify(trf!("No se ha copiado: {}", crate::lang::message(&e)));
                return Some(None);
            }
            Err(_) => self.outgoing = known,
        }
        if cut {
            // The cursor stays where they were: pasted right away, they are back in their place.
            if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                let with = v.cursor_pos();
                if let Some(s) = with.and_then(|w| v.editor()?.anchor_of(chosen[0].0, w)) {
                    v.go_to_pos((s, s));
                }
            }
            self.make(Action::WriterLayout(super::writer_layout::Am::DeleteObject));
        }
        Some(Some(WindowCommand::Copy(String::new())))
    }
    /// Several pictures or shapes chosen as text, with nothing written: as shapes too for the slides and the
    /// sheets, those of each page under those of the one before.
    pub(super) fn offer_pictures(&mut self, ids: &[u32]) {
        let Some(View::Word(v)) = self.view() else { return };
        let near = v.cursor().map_or(0, |c| c.0);
        let all: Vec<ObjectView> = ids.iter().take(MAX_PICTURES + 1).filter_map(|id| v.find_object(*id, near)).collect();
        if all.is_empty() || all.len() != ids.len() || all.len() > MAX_PICTURES {
            return;
        }
        let first = all.iter().map(|o| o.page_idx).min().unwrap_or(0);
        let boxes: Vec<_> = all.iter().map(|o| {
            let down: f32 = v.pages[first..o.page_idx].iter().map(|p| p.height).sum();
            (o.id, [o.bbox[0], o.bbox[1] + down, o.bbox[2], o.bbox[3]])
        }).collect();
        if let (Some(b), Some(others)) = (self.shapes_for_others(&boxes).filter(|b| b.len() <= MAX_COPY / 2), self.outgoing.clone()) {
            self.outgoing = Some(Arc::new(clip::Both(Arc::new(clip::Ready(clip::SHAPES, Arc::new(b))), others)));
        }
    }
    /// `None` if they cannot be shapes there.
    fn shapes_for_others(&mut self, chosen: &[(u32, [f32; 4])]) -> Option<Vec<u8>> {
        clip::guarded(|| {
            let s = self.writer_editor(|e| e.for_slides(chosen))??;
            presentation::edit::shapes_of_a_text(&s.xml, &s.pictures, &s.links, &s.charts, s.theme.as_deref())
        })
    }
    fn keep_copy(&mut self, clip: Arc<Clip>, named: Vec<(String, u64)>, w: Carried, (partial, words): (bool, bool), others: Arc<dyn Render>) {
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return };
        self.writer_editor(|e| e.keep_for(&clip));
        let key = new_key();
        let parts = w.parts.map(|q| Arc::new(Mutex::new(q)));
        self.writer_copy = Some(Copied { tab, key, clip, parts: parts.clone(), named });
        self.outgoing = Some(Arc::new(Out { key, partial, words, parts: parts.filter(|_| w.size <= MAX_COPY), others }));
    }
    /// How they look together, for the programs that only take pictures.
    fn drawn_together(&mut self, d: &document::Document, chosen: &[(u32, [f32; 4])]) -> Option<Picture> {
        let page = layout::layout(d, &mut self.fonts).into_iter().next()?;
        let [x0, y0, x1, y1] = render::sprite::bounds(&page.commands).or_else(|| {
            let far = |f: fn(f32, f32) -> f32, k: usize, n: usize| chosen.iter().map(|c| c.1[k] + if n > 0 { c.1[n] } else { 0. }).reduce(f);
            Some([far(f32::min, 0, 0)?, far(f32::min, 1, 0)?, far(f32::max, 0, 2)?, far(f32::max, 1, 3)?])
        })?;
        Some(Picture { commands: page.commands, area: [x0 - EDGE, y0 - EDGE, x1 - x0 + 2. * EDGE, y1 - y0 + 2. * EDGE], ppi: 72. })
    }
    /// After copying text: it is also offered whole, with its drawings and all that the web pages do not
    /// say of its paragraphs. `false` if it has drawings, or tables with
    /// a place of their own, and that cannot be.
    pub(super) fn copy_whole_text(&mut self, clip: &Arc<Clip>, words: bool) -> bool {
        let Some(others) = self.outgoing.clone() else { return true };
        match self.writer_editor(|e| Ok::<_, String>((e.carry(clip, &[])?, e.named_in(clip)))) {
            Some(Ok((w, named))) => {
                self.keep_copy(clip.clone(), named, w, (clip.is_partial(), words), others);
                true
            }
            Some(Err(e)) if Editor::only_whole(clip) => {
                self.notify(trf!("No se ha copiado: {}", crate::lang::message(&e)));
                false
            }
            Some(Err(_)) | None => true,
        }
    }
    /// Pastes in the document what was copied in this one, in another or in another window. `text`:
    /// there is also text, and the drawings are part of it. False if that is not what there is.
    pub(super) fn paste_writer(&mut self, b: &[u8], text: bool) -> bool {
        let Some(r) = read(b) else { return false };
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return true;
        }
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return true };
        let own = self.writer_copy.take_if(|c| c.key == r.key);
        let here = own.as_ref().filter(|c| c.tab == tab).is_some_and(|c| self.writer_editor(|e| e.still_has(&c.clip, &c.named)) == Some(true));
        let (mut new, mut lost, mut done) = (vec![], false, false);
        // Kept here it is whole, also when it does not fit in the clipboard.
        let parts = if here { None } else { own.as_ref().and_then(|c| c.parts.as_ref()?.lock().ok()?.whole().ok()) };
        if !here && parts.is_none() && r.data.is_empty() {
            self.writer_copy = own.or(self.writer_copy.take());
            // Said at the end: what the others understand may still be pasted.
            self.paste_lacks = true;
            return false;
        }
        let (data, partial, keep) = (r.data.to_vec(), r.partial, self.keeps_look());
        self.pasting.took = Some(if here { super::paste_look::Took::Own } else { super::paste_look::Took::Themed });
        let words = r.words && self.word_spaces();
        self.edit_word(|e, s| {
            let put = |e: &mut Editor| {
                let (s, ids) = match &own {
                    Some(c) if here => e.paste_objects(s, &c.clip)?,
                    _ => {
                        let q = match parts {
                            Some(q) => q,
                            None => Package::from_bytes(data).map_err(|_| "lo copiado no se puede leer")?,
                        };
                        let (s, ids, l) = clip::guarded(|| Some(e.paste_carried(s, q, partial, keep))).ok_or("no se ha podido hacer")??;
                        lost = l;
                        (s, ids)
                    }
                };
                (new, done) = (ids, true);
                Ok(s)
            };
            if words { e.put_words(s, put) } else { e.paste_in_gap(s, put) }
        });
        if own.is_some() {
            self.writer_copy = own;
        }
        if lost {
            self.notify("Algunos objetos no se han podido traer");
        }
        if done && !text {
            self.choose_objects(&new);
        }
        // What this document cannot take may still be a picture or a chart.
        done
    }
}
/// Nothing for the others.
struct Nothing;
impl Render for Nothing {
    fn formats(&self) -> Vec<&'static str> {
        vec![]
    }
    fn render(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
}

impl App {
    /// An arrow moves the floating objects that are chosen, as on a slide: 1 mm, 10 with Shift, one
    /// pixel with Alt. False if it is for the text.
    pub(super) fn nudge_chosen(&mut self, k: Key, m: Mods) -> bool {
        let all = self.all_chosen();
        if all.is_empty() || all.iter().any(|o| !o.floating) {
            return false;
        }
        let Some(View::Word(v)) = self.view() else { return false };
        let step = if m.alt { 1. / v.scale().max(0.01) } else { MM * if m.shift { 10. } else { 1. } };
        let by = match k {
            Key::Left => [-step, 0.],
            Key::Right => [step, 0.],
            Key::Up => [0., -step],
            _ => [0., step],
        };
        let boxes: Vec<(u32, [f32; 4])> = all.iter().map(|o| (o.id, v.hung_box(o))).collect();
        self.edit_word(|e, s| e.nudge_objects(s, &boxes, by));
        // The page may have been laid out again with them elsewhere.
        self.leave_chosen(all);
        true
    }
    /// Leaves them chosen, where they are now.
    pub(super) fn choose_objects(&mut self, ids: &[u32]) {
        let Some(View::Word(v)) = self.view() else { return };
        let near = v.cursor().map_or(0, |c| c.0);
        let mut all: Vec<ObjectView> = vec![];
        for id in ids {
            // Several, only if they could have been chosen by hand.
            if let Some(o) = v.find_object(*id, near).filter(|o| all.first().is_none_or(|f| f.floating && o.floating && f.page_idx == o.page_idx)) {
                all.push(o);
            }
        }
        self.leave_chosen(all);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use crate::clip::{Memory, Offer, Source};
    use document::edit::{NewShape, ShapeKind, Wrapper};

    fn png() -> Vec<u8> {
        clip::encode_png(&image::RgbaImage::from_pixel(40, 20, image::Rgba([200, 2, 3, 255]))).unwrap()
    }
    fn word(b: &mut Bench) -> &mut WordView {
        let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!("no document") };
        v
    }
    fn shape(kind: ShapeKind, x: f32, text: &str) -> NewShape {
        NewShape { kind, fill: Some(0x00FF00), shape_outline: None, text: text.into(), width: 80., height: 40., x: Some(x), y: 30. }
    }
    /// A picture, a text box, an ellipse and a group, all floating.
    fn four() -> Bench {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.edit_word(|e, s| e.paste_text(s, "first\nlast"));
        b.app.edit_word(|e, s| {
            let s = e.insert_image(s, png(), "png", 40, 20)?;
            Ok((s.0, s.1))
        });
        b.paint();
        let id = drawings(&mut b)[0].id;
        b.app.edit_word(|e, s| {
            let s = e.object_size(s, id, 60., 45.)?;
            let s = e.describe_object(s, id, Some("Photo"), "a red one")?;
            let s = e.set_object_link(s, id, Some("https://example.com/"))?;
            let s = e.crop_object(s, id, [0.1, 0., 0., 0.])?;
            let s = e.turn_object(s, id, 15.)?;
            e.wrap(s, id, Wrapper::Square)
        });
        for f in [shape(ShapeKind::TextBox, 200., "in a box"), shape(ShapeKind::Ellipse, 300., ""), shape(ShapeKind::Rectangle, 400., "g1"), shape(ShapeKind::Rounded, 490., "g2")] {
            b.app.edit_word(|e, s| e.insert_shape(s, &f));
        }
        b.paint();
        let v = drawings(&mut b);
        assert_eq!(v.len(), 5);
        b.app.leave_chosen(v.into_iter().filter(|o| o.bbox[0] > 350.).collect());
        b.app.make(Action::WriterLayout(super::super::writer_layout::Am::Group));
        b.paint();
        assert_eq!(drawings(&mut b).len(), 4);
        b.app.leave_chosen(vec![]);
        b
    }
    fn drawings(b: &mut Bench) -> Vec<ObjectView> {
        let v = word(b);
        let mut ids = vec![];
        for g in &v.pages {
            ids.extend(g.objects.iter().filter_map(|o| v.editor()?.object_at(document::edit::TextPos { p: o.source.p, i: o.source.begin })));
        }
        ids.iter().filter_map(|id| v.find_object(*id, 0)).collect()
    }
    /// How each one is, from left to right.
    fn told(b: &mut Bench) -> Vec<(document::edit::ObjectInfo, Option<String>, [f32; 4], f32)> {
        let v = drawings(b);
        let e = word(b).editor().unwrap();
        let mut v: Vec<_> = v.iter().map(|o| (document::edit::ObjectInfo { id: 0, ..e.object_info(o.id).unwrap() }, e.object_link(o.id), o.bbox.map(f32::round), o.turn)).collect();
        v.sort_by(|a, b| a.2[0].total_cmp(&b.2[0]));
        v
    }
    fn all(b: &mut Bench) {
        let v = drawings(b);
        b.app.leave_chosen(v);
    }
    fn take(b: &mut Bench, a: Action) -> Memory {
        let Some(WindowCommand::Copy(s)) = b.app.make(a) else { panic!("nothing copied: {:?}", b.app.tabs[b.app.current].note) };
        b.paint();
        Memory(Some(Offer::new(s, b.app.take_extra())))
    }
    fn chosen(b: &mut Bench) -> usize {
        b.app.all_chosen().len()
    }

    #[test]
    fn several_cut_come_back_all_as_they_were() {
        let mut b = four();
        let was = told(&mut b);
        assert_eq!((was[0].0.name.as_str(), was[0].0.alt_text.as_str(), was[0].1.as_deref()), ("Photo", "a red one", Some("https://example.com/")));
        all(&mut b);
        // The cursor was in another paragraph: it goes where they were.
        let start = word(&mut b).editor().unwrap().start();
        word(&mut b).go_to_pos((start, start));
        let mut m = take(&mut b, Action::Cut);
        assert_ne!(word(&mut b).cursor_pos().unwrap().p, start.p);
        assert_eq!(drawings(&mut b).len(), 0);
        assert!(m.text().is_none() && m.image().is_some());
        b.app.paste_from(&mut m);
        b.paint();
        assert_eq!(told(&mut b), was);
        assert_eq!(chosen(&mut b), 4);
        // In a document that was open too.
        b.app.make(Action::NewDocument);
        b.app.edit_word(|e, s| e.paste_text(s, "first\nlast"));
        b.app.paste_from(&mut m);
        b.paint();
        assert_eq!(told(&mut b), was);
        assert_eq!(chosen(&mut b), 4);
        // One step to undo.
        b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, Some("z"));
        b.paint();
        assert_eq!(drawings(&mut b).len(), 0);
    }
    /// A paragraph of each kind that a web page would not say whole.
    const PLAIN: &str = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Quote9"/></w:pPr><w:r><w:t>with a style</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="FFE699"/></w:pPr><w:r><w:t>on a colour</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:shd xmlns:ro="urn:rustyoffice:odf" w:val="clear" w:color="auto" w:fill="800080" ro:gradient="linear 90 0:FF0000 1:0000FF"/></w:pPr><w:r><w:t>on a gradient</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:keepNext/><w:pBdr><w:left w:val="single" w:sz="24" w:space="4" w:color="FF0000"/></w:pBdr><w:tabs><w:tab w:val="right" w:pos="5000" w:leader="dot"/></w:tabs><w:spacing w:before="60" w:after="180" w:line="300" w:lineRule="exact"/><w:ind w:left="700" w:hanging="300"/></w:pPr><w:r><w:t>a line</w:t><w:tab/><w:t>7</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:spacing w:val="40"/><w:lang w:val="fr-FR"/></w:rPr><w:t>en français</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>the end</w:t></w:r></w:p>"#
    );
    fn plain(b: &mut Bench) {
        let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let mut change = |part: &str, from: &str, to: &str, new: &str| {
            let x = String::from_utf8(q.part(part).unwrap()).unwrap();
            let (a, b) = (x.find(from).unwrap(), x.find(to).unwrap());
            q.set(part, format!("{}{}{}", &x[..a], new.replace("urn:rustyoffice:odf", ooxml::chart::ODF_URI), &x[b..]).into_bytes());
        };
        change("word/document.xml", "<w:p", "<w:sectPr", PLAIN);
        change("word/styles.xml", "</w:styles>", "</w:styles>", r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="Quote9"><w:name w:val="My quote"/><w:pPr><w:jc w:val="right"/></w:pPr><w:rPr><w:i/><w:color w:val="336699"/></w:rPr></w:style>"#);
        let t = testdir::TempDir::new("plain-copy");
        let p = t.join("plain.docx");
        std::fs::write(&p, q.write().unwrap()).unwrap();
        b.app.open(p);
        b.wait();
        b.paint();
        b.app.prepare_word().unwrap();
    }
    /// The paragraphs from the first that says so: how they are, and the letters of each.
    fn looks(b: &mut Bench, from: &str) -> Vec<String> {
        let d = &word(b).editor().unwrap().doc;
        let mut v: Vec<String> = vec![];
        for b in &d.sections[0].blocks {
            let document::Block::Paragraph(p) = b else { continue };
            let said = p.logical();
            if v.is_empty() && said != from {
                continue;
            }
            let mut look = p.prop.clone();
            look.style.clear();
            v.push(format!("{said} {look:?} {:?}", p.chunks.iter().map(|c| &c.prop).collect::<Vec<_>>()));
        }
        v
    }
    #[test]
    fn text_alone_is_the_same_in_another_document() {
        let mut b = Bench::new();
        plain(&mut b);
        let was = looks(&mut b, "with a style");
        assert_eq!(was.len(), 6);
        b.app.make(Action::All);
        let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
        let mut m = Memory(Some(Offer::new(s, b.app.take_extra())));
        // The others have what they had.
        assert!(m.html().unwrap().contains("en français") && m.text().unwrap().contains("on a colour"));
        let end = |b: &mut Bench| b.app.edit_word(|e, _| { let s = e.final_(); e.split((s, s)) });
        // Here, in another document and in another window.
        end(&mut b);
        b.app.paste_from(&mut m);
        let here = looks(&mut b, "with a style");
        assert_eq!(here[6..], was);
        let mut other = Bench::new();
        for b in [&mut b, &mut other] {
            b.app.make(Action::NewDocument);
            b.app.edit_word(|e, s| e.paste_text(s, "first"));
            end(b);
            b.app.paste_from(&mut m);
            b.paint();
            assert_eq!(looks(b, "with a style"), was);
            let styles = b.app.writer_editor(|e| e.styles()).unwrap();
            assert!(styles.iter().any(|s| s.1 == "My quote"), "{styles:?}");
            let bytes = b.app.tabs[b.app.current].bytes().unwrap();
            testdir::package::check("plain text from another document", &bytes);
            // One step, and nothing else is left.
            b.app.make(Action::Undo);
            assert_eq!(word(b).editor().unwrap().doc.sections[0].blocks.len(), 2);
            b.app.make(Action::Redo);
            assert_eq!(looks(b, "with a style"), was);
            // Without format it is only the text.
            b.app.make(Action::Undo);
            b.app.values_only = true;
            b.app.paste_from(&mut m);
            let v = looks(b, "on a colour");
            assert!(v.len() == 5 && !v[0].contains("background: Some"), "{v:?}");
        }
    }
    #[test]
    fn some_words_take_the_paragraph_where_they_go() {
        let mut b = Bench::new();
        plain(&mut b);
        // From the middle of the one with a colour.
        let p = { let e = word(&mut b).editor().unwrap(); let document::Block::Paragraph(p) = &e.doc.sections[0].blocks[1] else { panic!() }; p.id };
        let at = |i| document::edit::TextPos { p, i };
        word(&mut b).go_to_pos((at(3), at(4)));
        let mut m = take(&mut b, Action::Copy);
        b.app.make(Action::NewDocument);
        b.app.edit_word(|e, s| e.paste_text(s, "xy"));
        b.app.paste_from(&mut m);
        let v = looks(&mut b, "xya");
        assert!(v.len() == 1 && !v[0].contains("background: Some"), "{v:?}");
    }
    #[test]
    fn each_one_alone() {
        for k in 0..4 {
            let mut b = four();
            let was = told(&mut b);
            let mut v = drawings(&mut b);
            v.sort_by(|a, b| a.bbox[0].total_cmp(&b.bbox[0]));
            b.app.leave_chosen(vec![v[k]]);
            let mut m = take(&mut b, Action::Cut);
            assert_eq!(drawings(&mut b).len(), 3, "{k}");
            b.app.paste_from(&mut m);
            b.paint();
            assert_eq!(told(&mut b), was, "{k}");
            // In another window it is a new program: nothing is remembered.
            let mut o = Bench::new();
            o.app.make(Action::NewDocument);
            o.app.edit_word(|e, s| e.paste_text(s, "first\nlast"));
            o.app.paste_from(&mut m);
            o.paint();
            assert_eq!(told(&mut o), [was[k].clone()], "{k}");
            // The others take the picture.
            for new in [App::new_workbook as fn(&mut App), App::new_presentation] {
                let mut o = Bench::new();
                new(&mut o.app);
                o.paint();
                let before = objects(&mut o);
                o.app.paste_from(&mut m);
                o.paint();
                assert_eq!(objects(&mut o), before + 1, "{k}");
            }
        }
    }
    #[test]
    fn arrows_move_what_is_chosen() {
        let mut b = four();
        all(&mut b);
        let was = told(&mut b);
        let press = |b: &mut Bench, k: super::super::Key, m: Mods| {
            b.app.key(k, m, None);
            b.paint();
        };
        use super::super::Key::{Down, Right};
        press(&mut b, Right, Mods { shift: true, ..Default::default() });
        press(&mut b, Down, Mods { shift: true, ..Default::default() });
        press(&mut b, Down, Mods { alt: true, ..Default::default() });
        let now = told(&mut b);
        for (a, z) in was.iter().zip(&now) {
            assert!((z.2[0] - a.2[0] - 28.3).abs() < 1.1 && (z.2[1] - a.2[1] - 29.).abs() < 1.6, "{:?} {:?}", a.2, z.2);
            assert_eq!((&a.0, &a.1, a.3), (&z.0, &z.1, z.3));
        }
        assert_eq!(chosen(&mut b), 4);
        for _ in 0..3 {
            b.app.make(Action::Undo);
        }
        b.paint();
        assert_eq!(told(&mut b), was);
    }
    fn objects(b: &mut Bench) -> usize {
        match b.app.view() {
            Some(View::Sheet(v)) => v.sheet().unwrap().objects.len(),
            Some(View::Slides(v)) => v.shapes().len(),
            _ => panic!(),
        }
    }
    /// The text that has them takes them too.
    #[test]
    fn text_with_drawings_to_another_document() {
        let mut b = four();
        let was = told(&mut b);
        b.app.make(Action::All);
        let mut m = take(&mut b, Action::Cut);
        assert!(m.text().is_some() && m.has(clip::HTML));
        for _ in 0..2 {
            b.app.paste_from(&mut m);
            b.paint();
            assert_eq!(told(&mut b), was);
            b.app.make(Action::NewDocument);
        }
    }
    /// More than fits in the clipboard: it is cut all the same, for this document and for the
    /// others of this window. In another window it is said.
    #[test]
    fn a_lot_is_cut_too() {
        let heavy = |n: u8| {
            let mut b = png();
            b.resize(30 << 20, n);
            b
        };
        for text in [false, true] {
            let mut b = Bench::new();
            b.app.make(Action::NewDocument);
            b.app.edit_word(|e, s| e.paste_text(s, "first\nlast"));
            for n in [1, 2] {
                b.app.edit_word(|e, s| e.insert_image(s, heavy(n), "png", 40, 20));
            }
            b.paint();
            for o in drawings(&mut b) {
                b.app.edit_word(|e, s| e.wrap(s, o.id, Wrapper::Square));
            }
            b.paint();
            let was = told(&mut b);
            assert_eq!(was.len(), 2);
            if text { b.app.make(Action::All); } else { all(&mut b); }
            let mut m = take(&mut b, Action::Cut);
            assert_eq!(drawings(&mut b).len(), 0);
            let sent = m.0.as_ref().unwrap().get(clip::SHAPES).unwrap();
            assert!(sent.len() < 1 << 20 && read(&sent).unwrap().data.is_empty());
            b.app.paste_from(&mut m);
            b.paint();
            assert_eq!(told(&mut b), was);
            b.app.make(Action::NewDocument);
            b.app.edit_word(|e, s| e.paste_text(s, "first\nlast"));
            b.app.paste_from(&mut m);
            b.paint();
            assert_eq!(told(&mut b).len(), 2);
            for o in drawings(&mut b) {
                assert_eq!(word(&mut b).editor_mut().unwrap().image_data(o.id).unwrap().0.len(), 30 << 20);
            }
            let mut o = Bench::new();
            o.app.make(Action::NewDocument);
            o.app.paste_from(&mut m);
            o.paint();
            assert!(o.app.tabs[o.app.current].note.is_some(), "it is said");
            // And the first window still has it.
            b.app.make(Action::NewDocument);
            b.app.paste_from(&mut m);
            b.paint();
            assert_eq!(drawings(&mut b).len(), 2);
        }
    }
    #[test]
    fn what_cannot_be_taken_is_not_cut() {
        let mut b = four();
        // A picture whose file is not there.
        let e = word(&mut b).editor_mut().unwrap();
        e.lose_pictures();
        all(&mut b);
        assert!(b.app.make(Action::Cut).is_none() && b.app.take_extra().is_none());
        b.paint();
        assert_eq!((drawings(&mut b).len(), chosen(&mut b)), (4, 4));
        assert!(b.app.tabs[b.app.current].note.is_some());
    }
    #[test]
    fn what_comes_from_outside() {
        let mut b = four();
        all(&mut b);
        let m = take(&mut b, Action::Copy);
        let good = m.0.unwrap().get(clip::SHAPES).unwrap().to_vec();
        let r = read(&good).unwrap();
        assert!(r.partial && for_others(good.clone()).is_some_and(|b| b == r.inner && !b.is_empty()) && for_others(b"x".to_vec()).is_some());
        for n in 0..MARK.len() + 21 {
            assert!(read(&good[..n]).is_none(), "{n}");
        }
        let was = told(&mut b);
        // In another window, that has nothing of this one.
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.edit_word(|e, s| e.paste_text(s, "first\nlast"));
        for n in (0..good.len()).step_by(good.len() / 40) {
            b.app.paste_writer(&good[..n], false);
        }
        assert_eq!(drawings(&mut b).len(), 0);
        assert!(b.app.paste_writer(&good, false));
        b.paint();
        assert_eq!(told(&mut b).len(), was.len());
    }
    /// In a slide and in a sheet they are shapes with their text, as it is in the document.
    #[test]
    fn shapes_for_the_others() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        for (kind, fill, x, y, text) in [(ShapeKind::TextBox, 0xFFFFFF, 100., 500., "Read me"), (ShapeKind::Ellipse, 0x4060FF, 260., 540., "Night")] {
            let f = NewShape { kind, fill: Some(fill), shape_outline: Some((2., 0xCC0000)), text: text.into(), width: 120., height: 60., x: Some(x), y };
            b.app.edit_word(|e, s| e.insert_shape(s, &f));
        }
        b.paint();
        all(&mut b);
        let mut m = take(&mut b, Action::Copy);
        for drawing in [false, true] {
            if drawing { b.app.new_drawing() } else { b.app.new_presentation() }
            b.paint();
            let n = b.app.slides().unwrap().shapes().len();
            b.app.paste_from(&mut m);
            b.paint();
            let v = b.app.slides().unwrap();
            let f = v.shapes()[n..].to_vec();
            assert_eq!(f.len(), 2);
            // In the middle, as far from each other as they were.
            let (a, c) = (f[0].bbox, f[1].bbox);
            assert_eq!([c[0] - a[0], c[1] - a[1], a[2], a[3]].map(f32::round), [160., 40., 120., 60.]);
            assert!(a[1] > 0. && c[1] < 540., "{a:?} {c:?}");
            let bytes = b.app.tabs[b.app.current].bytes().unwrap();
            testdir::package::check("shapes of a text in a slide", &bytes);
            let x = String::from_utf8(ooxml::Package::from_bytes(bytes).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap();
            assert!(x.contains("Read me") && x.contains("Night") && x.contains("prst=\"ellipse\"") && x.contains("CC0000"), "{x}");
        }
        b.app.make(Action::New);
        b.paint();
        b.app.paste_from(&mut m);
        b.paint();
        let h = b.app.sheet_view().unwrap().sheet().unwrap();
        let [o] = &h.objects[..] else { panic!("{}", h.objects.len()) };
        assert!(!matches!(o.content, ::spreadsheet::Content::Image(_)));
        let c = ::spreadsheet::objects::bbox(&h, &o.anchor).map(|v| (v * 0.75).round());
        assert_eq!([c[2], c[3]], [280., 100.]);
        let bytes = b.app.tabs[b.app.current].bytes().unwrap();
        testdir::package::check("shapes of a text in a sheet", &bytes);
    }
}
