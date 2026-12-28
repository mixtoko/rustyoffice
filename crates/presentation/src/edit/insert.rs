//! Loose fields in the text (date, time, slide number), another picture in the place of one,
//! summary slides and photo albums.
use super::*;

/// A field that can go anywhere in a text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextField {
    Date,
    Time,
    Number,
    /// How many slides there are.
    Count,
    /// What the slide is called: its name, or its title.
    Title,
    /// Name of the file.
    File,
    Author,
}
impl TextField {
    pub const ALL: [(&'static str, TextField); 7] = [("Fecha", TextField::Date), ("Hora", TextField::Time), ("Número de diapositiva", TextField::Number), ("Número total de diapositivas", TextField::Count), ("Título de la diapositiva", TextField::Title), ("Nombre del archivo", TextField::File), ("Autor", TextField::Author)];
    fn kind(self) -> (&'static str, &'static str) {
        match self {
            TextField::Date => ("datetime1", "{1D8BD707-D9CF-40AE-B4C6-C98DA3205C09}"),
            TextField::Time => ("datetime10", "{2A0A8A44-6E6B-4F7D-9C43-2B1E0E5E1A3B}"),
            TextField::Number => ("slidenum", "{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}"),
            TextField::Count => ("slidecount", "{5D2C7A56-0C5B-4B0C-8E43-7B1C5E0F9D21}"),
            TextField::Title => ("slidename", "{3B360DDE-403A-4F61-87CB-A24DFB672976}"),
            TextField::File => ("file3", "{6F7A00F0-ECDB-4B11-B633-F725D1D13621}"),
            TextField::Author => ("author", "{25C4D441-E854-42F5-BAD9-8E8D633D9C50}"),
        }
    }
}
/// One of the pictures of an album: its bytes, kind, size in pixels and name.
pub struct AlbumPicture {
    pub bytes: Vec<u8>,
    pub ext: String,
    pub size: (u32, u32),
    pub name: String,
}

impl Editor {
    /// A field in the place of `from..until` of a text. Returns the body and where it ends.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_field(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, field: TextField, format: &[TextFormat]) -> R<(u32, BodyPos)> {
        let (kind, id) = field.kind();
        let shown = match field {
            TextField::Number if i >= MASTER => "‹#›".into(),
            TextField::Number => (self.first_number() + i as i64).to_string(),
            TextField::Count => self.num().to_string(),
            TextField::Title | TextField::File | TextField::Author => self.name_shown(i, kind),
            _ => crate::dates::shown(kind, None).unwrap_or_default(),
        };
        self.text(i, shape, body, false, |a, t, p| {
            let d = if from != until { text_edit::delete(a, t, from, until, p) } else { from };
            text_edit::write_field(a, t, d, &shown, (kind, id), format, p)
        })
    }
    /// Text stored in a naming field of slide `i`, for programs that do not work it out.
    pub(super) fn name_shown(&mut self, i: usize, kind: &str) -> String {
        let v = match kind {
            "slidename" if i >= MASTER => "‹…›".into(),
            "slidename" => {
                let name = self.nombre_pagina(i).filter(|n| !crate::names::automatic(n)).or_else(|| self.outline(i).title.filter(|t| !t.trim().is_empty()));
                name.unwrap_or_else(|| (self.first_number() + i as i64).to_string())
            }
            "author" => {
                if self.q.author.is_none() {
                    self.q.author = Some(ooxml::properties::read(&mut self.q).author);
                }
                self.q.author.clone().unwrap_or_default()
            }
            _ => self.q.path.as_deref().map(|p| crate::names::of_file(p, kind)).unwrap_or_default(),
        };
        // An empty field could not be seen nor picked.
        if v.trim().is_empty() { "‹…›".into() } else { v }
    }
    /// Where the document is, for the fields that say it.
    pub fn set_path(&mut self, path: Option<&str>) {
        if self.q.path.as_deref() != path {
            self.names_changed |= self.q.path.is_some();
            self.q.path = path.map(Into::into);
            self.names_version += 1;
        }
    }
    pub fn has_path(&self) -> bool {
        self.q.path.is_some()
    }
    /// Who wrote the document, once it is changed in its properties.
    pub fn set_author(&mut self, author: &str) {
        if self.q.author.as_deref() != Some(author) {
            // The first time it is only told who it was.
            self.names_changed |= self.q.author.is_some();
            self.q.author = Some(author.into());
            self.names_version += 1;
        }
    }
    /// Another picture in the place of the one of a shape: the same middle, as big as fits in its
    /// box; the crop goes, and everything else (line, effects, animations) stays. A video keeps its box, that is
    /// of its shape: the picture is only its poster.
    pub fn change_image(&mut self, i: usize, id: u32, b: Vec<u8>, ext: &str, size: (u32, u32)) -> R<()> {
        self.swap_image(i, id, b, ext, Some(size))
    }
    /// The same picture with other colours: its place and its crop stay.
    pub fn recolor_image(&mut self, i: usize, id: u32, b: Vec<u8>, ext: &str) -> R<()> {
        self.swap_image(i, id, b, ext, None)
    }
    fn swap_image(&mut self, i: usize, id: u32, b: Vec<u8>, ext: &str, size: Option<(u32, u32)>) -> R<()> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        self.load(i)?;
        let is_picture = |f: &Elem| f.is("pic") && f.child("blipFill").and_then(|b| b.child("blip")).is_some();
        if !Self::shape_mut(&mut self.xml(i)?.0.clone(), id).is_ok_and(|f| is_picture(f)) {
            return Err("eso no es una imagen".into());
        }
        let media = self.image_part(b, ext);
        self.make(None, |e| {
            let x = e.touch(i)?;
            let rid = add_rel(&mut x.1, dir_of(&part), "image", &media, false);
            let rp = prefix(&mut x.0.root, RNS, "r");
            let pa = prefix(&mut x.0.root, A, "a");
            let mut f = Self::shape_mut(&mut x.0, id)?.clone();
            let fill = f.child_mut("blipFill").ok_or("eso no es una imagen")?;
            if size.is_some() {
                fill.remove("srcRect");
            }
            let blip = fill.child_mut("blip").ok_or("eso no es una imagen")?;
            blip.remove_attr(&format!("{rp}:link"));
            blip.set_attr(&format!("{rp}:embed"), &rid);
            // The drawing some pictures carry besides (SVG) was of the other one.
            blip.remove("extLst");
            if let Some((g, size)) = stroke::xf_of(&f).zip(size.filter(|_| !super::media::is_video(&f))) {
                let k = (g.w / size.0.max(1) as f32).min(g.h / size.1.max(1) as f32);
                let (w, h) = (size.0.max(1) as f32 * k, size.1.max(1) as f32 * k);
                if w > 0. && h > 0. {
                    set_xfrm(&mut x.0, &mut f, [g.x + (g.w - w) / 2., g.y + (g.h - h) / 2., w, h], &pa);
                }
            }
            *Self::shape_mut(&mut x.0, id)? = f;
            stroke::reconnect(&mut x.0);
            Ok(())
        })
    }
    /// The picture of a shape as it was put in, and its extension.
    pub fn image_data(&mut self, i: usize, id: u32) -> Option<(Vec<u8>, String)> {
        let rels = self.rels(i).ok()?;
        let x = self.xml(i).ok()?;
        let blip = x.0.root.find(id).filter(|f| f.is("pic"))?.child("blipFill")?.child("blip")?;
        let part = rels.get(&blip.attr("embed")?).filter(|r| !r.external)?.target.clone();
        let ext = part.rsplit_once('.').map(|x| x.1.to_lowercase())?;
        self.q.refresh();
        Some((self.q.part(&part).ok()?, ext))
    }
    fn image_part(&mut self, b: Vec<u8>, ext: &str) -> String {
        let ext = if ext == "jpeg" { "jpg" } else { ext };
        let media = self.free_part("ppt/media", "imagen", ext);
        self.q.set(&media, b);
        self.added.push((media.clone(), if ext == "jpg" { "image/jpeg".to_string() } else { format!("image/{ext}") }));
        media
    }
    /// The layout with those placeholders, or the nearest one.
    pub(super) fn layout_with(&self, kinds: &[&str]) -> usize {
        let has = |l: &Layout| kinds.iter().all(|k| l.bookmarks.iter().any(|m| m.0 == *k || (*k == "obj" && m.0 == "body")));
        // Each master of an ODP has them all, also that of its first slide, with the title in the middle.
        let low = |l: &Layout| l.title.is_some_and(|t| t[1] > self.reader.height * 0.4);
        (0..self.layouts.len()).filter(|k| has(&self.layouts[*k])).min_by_key(|k| (self.layouts[*k].bookmarks.len(), low(&self.layouts[*k]))).unwrap_or(0)
    }
    /// The layout of a slide with a title and a text.
    pub fn content_layout(&self) -> usize {
        self.layout_with(&["title", "obj"])
    }
    /// Writes lines in the first placeholder of one of those kinds.
    pub(super) fn fill_placeholder(&mut self, i: usize, kinds: &[&str], lines: &[String]) -> R<()> {
        let lang = crate::text_language();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let Some(id) = tree_of(&x.0.root).and_then(|t| t.elems().find(|f| placeholder_of(f).is_some_and(|m| kinds.contains(&m.0.as_str()))).map(|f| f.id)) else { return Ok(()) };
            let body = Self::body(&mut x.0, id, 0)?;
            let paragraphs: Vec<Elem> = lines.iter().map(|l| x.0.from_text(&format!("<{pa}:p><{pa}:r><{pa}:rPr lang=\"{lang}\"/><{pa}:t>{}</{pa}:t></{pa}:r></{pa}:p>", ooxml::tree::escape(l)))).collect();
            let t = x.0.root.find_mut(body).ok_or("el texto ya no está")?;
            t.children.retain(|h| !matches!(h, Child::E(p) if p.is("p")));
            t.children.extend(paragraphs.into_iter().map(Child::E));
            Ok(())
        })
    }
    /// Slides at the end with the titles of some others, twelve in each. Returns the first one.
    pub fn summary(&mut self, slides: &[usize], title: &str) -> R<usize> {
        let n = self.num();
        let titles: Vec<String> = slides.iter().filter(|i| **i < n).map(|i| self.title(*i)).filter(|t| !t.is_empty()).collect();
        if titles.is_empty() {
            return Err("esas diapositivas no tienen título".into());
        }
        let k = self.layout_with(&["title", "obj"]);
        self.group(|e| {
            for t in titles.chunks(12) {
                let i = e.new_slide(Some(e.num() - 1), k)?;
                e.fill_placeholder(i, &["title", "ctrTitle"], &[title.to_string()])?;
                e.fill_placeholder(i, &["obj", "body"], t)?;
            }
            Ok(n)
        })
    }
    /// Slides after `at` with pictures, `per_slide` (1, 2 or 4) in each, and their names under
    /// them if wanted. Returns where the first one is.
    pub fn photo_album(&mut self, at: usize, pictures: Vec<AlbumPicture>, per_slide: usize, names: bool) -> R<usize> {
        if pictures.is_empty() {
            return Err("no hay imágenes".into());
        }
        let per = per_slide.clamp(1, 4);
        let k = (0..self.layouts.len()).min_by_key(|k| self.layouts[*k].bookmarks.len()).unwrap_or(0);
        let (sw, sh) = self.size_of(at);
        let (cols, rows) = match per {
            1 => (1, 1),
            2 => (2, 1),
            _ => (2, 2),
        };
        let edge = sw.min(sh) * if per == 1 { 0.03 } else { 0.05 };
        // The names are read from far away: as large as the room there is.
        let letters: f32 = [20., 18., 14.][rows + cols - 2];
        let tall = letters * 1.2 + 10.;
        let under = if names { tall + 2. } else { 0. };
        let (cw, ch) = ((sw - edge * (cols + 1) as f32) / cols as f32, (sh - edge * (rows + 1) as f32) / rows as f32 - under);
        if cw < 1. || ch < 1. {
            return Err("la diapositiva es demasiado pequeña".into());
        }
        let first = (at + 1).min(self.num());
        self.group(|e| {
            let mut i = at;
            for (n, p) in pictures.into_iter().enumerate() {
                let place = n % per;
                if place == 0 {
                    i = e.new_slide(Some(i), k)?;
                    // Only pictures: the empty places of a layout would be in the way.
                    e.make(None, |e| {
                        if let Some(t) = tree_mut(&mut e.touch(i)?.0.root) {
                            t.children.retain(|h| !matches!(h, Child::E(f) if placeholder_of(f).is_some()));
                        }
                        Ok(())
                    })?;
                }
                let (x, y) = (edge + (place % cols) as f32 * (cw + edge), edge + (place / cols) as f32 * (ch + under + edge));
                let (w, h) = (p.size.0.max(1) as f32, p.size.1.max(1) as f32);
                let s = (cw / w).min(ch / h);
                let c = [x + (cw - w * s) / 2., y + (ch - h * s) / 2., w * s, h * s];
                let id = e.insert_image(i, p.bytes, &p.ext, p.size.0, p.size.1)?;
                e.set_boxes(i, &[(id, c)])?;
                if names {
                    let t = e.insert_text_box(i, [x, c[1] + c[3] + 2., cw, tall])?;
                    let (body, end) = e.write(i, t, 0, BodyPos::default(), BodyPos::default(), &p.name, &[TextFormat::Size(letters)])?;
                    let _ = end;
                    e.paragraphs(i, t, body, 0, 0, ParaFormat::Align(1), &[(0, 0)])?;
                }
            }
            Ok(first)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::Fonts;

    fn texts(e: &mut Editor, i: usize) -> String {
        let mut s = String::new();
        text_of(&e.xml(i).unwrap().0.root, &mut s);
        s
    }
    #[test]
    fn fields_in_the_middle_of_a_text() {
        let mut e = Editor::blank();
        let t = e.insert_text_box(0, [10., 10., 300., 40.]).unwrap();
        let (b, p) = e.write(0, t, 0, BodyPos::default(), BodyPos::default(), "Page  of 9", &[]).unwrap();
        let at = BodyPos { p: 0, i: 5 };
        let (b, q) = e.insert_field(0, t, b, at, at, TextField::Number, &[]).unwrap();
        assert_eq!((q.i, e.logical(0, b, 0)), (6, "Page 1 of 9".to_string()));
        assert_eq!(p.i, 10);
        let x = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        assert!(x.contains("type=\"slidenum\""));
        // What is written after it does not go into the field, which is deleted whole.
        let (b, q) = e.write(0, t, b, q, q, "!", &[]).unwrap();
        assert_eq!(e.logical(0, b, 0), "Page 1! of 9");
        let (b, _) = e.delete_text(0, t, b, BodyPos { p: 0, i: 5 }, BodyPos { p: 0, i: 6 }).unwrap();
        assert_eq!((q.i, e.logical(0, b, 0)), (7, "Page ! of 9".to_string()));
        // The field erased, the letter and the field put in, each on its own.
        assert!(e.undo(false));
        assert_eq!(e.logical(0, b, 0), "Page 1! of 9");
        assert!(e.undo(false) && e.undo(false));
        assert_eq!(e.logical(0, b, 0), "Page  of 9");
        let (_, q) = e.insert_field(0, t, b, at, at, TextField::Time, &[]).unwrap();
        assert!(q.i >= 9 && crate::dates::shown("datetime10", None).unwrap().contains(':') && crate::dates::shown("datetime1", None).unwrap().contains('/'));
        e.draw(0, &mut Fonts::default()).unwrap();
    }
    /// Undoing what was erased brings it back without taking what had been typed before it.
    #[test]
    fn typing_and_erasing_are_undone_apart() {
        let mut e = Editor::blank();
        let t = e.insert_text_box(0, [10., 10., 300., 40.]).unwrap();
        let (mut b, mut p) = e.write(0, t, 0, BodyPos::default(), BodyPos::default(), "one ", &[]).unwrap();
        for c in ["t", "w", "o"] {
            (b, p) = e.write(0, t, b, p, p, c, &[]).unwrap();
        }
        for _ in 0..2 {
            (b, p) = e.delete_text(0, t, b, BodyPos { p: 0, i: p.i - 1 }, p).unwrap();
        }
        (b, _) = e.write(0, t, b, p, p, "x", &[]).unwrap();
        let mut seen = vec![e.logical(0, b, 0)];
        for _ in 0..3 {
            assert!(e.undo(false));
            seen.push(e.logical(0, b, 0));
        }
        assert_eq!(seen, ["one tx", "one t", "one two", "one "]);
        assert!(e.undo(true) && e.undo(true) && e.undo(true));
        assert_eq!(e.logical(0, b, 0), "one tx");
        // Typing over what is selected is a single step.
        let (mut b, mut p) = e.write(0, t, b, BodyPos { p: 0, i: 4 }, BodyPos { p: 0, i: 6 }, "n", &[]).unwrap();
        for c in ["e", "w"] {
            (b, p) = e.write(0, t, b, p, p, c, &[]).unwrap();
        }
        assert_eq!(e.logical(0, b, 0), "one new");
        assert!(e.undo(false));
        assert_eq!(e.logical(0, b, 0), "one tx");
    }
    #[test]
    fn a_picture_changes_and_keeps_its_place() {
        let mut e = Editor::blank();
        let id = e.insert_image(0, vec![1], "png", 100, 50).unwrap();
        e.set_boxes(0, &[(id, [100., 100., 200., 100.])]).unwrap();
        e.change_image(0, id, vec![2], "jpg", (100, 100)).unwrap();
        assert_eq!(e.site_of(0, id).unwrap().0, [150., 100., 100., 100.]);
        let rels = String::from_utf8(e.xml(0).unwrap().1.write()).unwrap();
        assert!(rels.contains("imagen1.jpg"));
        let s = e.insert_shape(0, 0, [0., 0., 10., 10.]).unwrap();
        assert!(e.change_image(0, s, vec![2], "jpg", (1, 1)).is_err());
        assert!(e.undo(false) && e.undo(false));
        assert_eq!(e.site_of(0, id).unwrap().0, [100., 100., 200., 100.]);
    }
    #[test]
    fn summary_and_album() {
        let mut e = Editor::blank();
        assert!(e.summary(&[0], "Summary").is_err());
        e.new_slide(Some(0), 1).unwrap();
        for i in 0..2 {
            e.fill_placeholder(i, &["title", "ctrTitle"], &[format!("Title <{i}>")]).unwrap();
        }
        let i = e.summary(&[0, 1], "Summary").unwrap();
        assert_eq!((i, e.num(), e.title(2)), (2, 3, "Summary".to_string()));
        assert!(texts(&mut e, 2).contains("Title <0>\nTitle <1>"), "{}", texts(&mut e, 2));
        let v: Vec<AlbumPicture> = (0..5).map(|k| AlbumPicture { bytes: vec![k], ext: "png".into(), size: (400, 300), name: format!("Photo {k}") }).collect();
        assert_eq!(e.photo_album(0, v, 4, true).unwrap(), 1);
        assert_eq!(e.num(), 5);
        assert!(texts(&mut e, 1).contains("Photo 3") && texts(&mut e, 2).contains("Photo 4"));
        // Inside the page and apart from each other.
        let (w, h) = e.sizes();
        let v = e.draw(1, &mut Fonts::default()).unwrap().1;
        assert_eq!(v.len(), 4, "the names; these pictures cannot be drawn");
        assert!(v.iter().all(|f| f.bbox[0] > 0. && f.bbox[1] > 0. && f.bbox[0] + f.bbox[2] < w && f.bbox[1] + f.bbox[3] < h + 1.));
        assert!(v.iter().all(|f| f.text.as_ref().unwrap().checkpoints[0].size == 14.));
        assert!(e.undo(false));
        assert_eq!(e.num(), 3);
        assert!(e.undo(false));
        assert_eq!(e.num(), 2);
        e.bytes().unwrap();
    }
}
