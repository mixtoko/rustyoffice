//! Drawing shapes in an ODT, written by the writer of ODF drawings.
use super::*;
use std::sync::Arc;
use crate::slides::model::{DashStyle, Emu, Fill, Kind, Shape, PT};
use crate::slides::write_odp::in_text::{self, Definitions, Media};

/// What the shapes of the document share.
#[derive(Default)]
pub(super) struct Drawings {
    pub definitions: Definitions,
    media: Media,
}

struct Host<'w, 'd> {
    w: &'w mut OdtWriter<'d>,
    texts: &'w [(u32, Vec<Block>)],
    /// The same, written.
    written: Vec<(u32, String)>,
    charts: &'w [Chart],
    /// How the text goes around the outer shape, for its style.
    around: String,
}
impl in_text::Host for Host<'_, '_> {
    fn text(&mut self, id: u32) -> Option<String> {
        self.written.iter().find(|t| t.0 == id).map(|t| t.1.clone())
    }
    fn letter(&mut self, id: u32) -> Option<String> {
        let blocks = &self.texts.iter().find(|t| t.0 == id)?.1;
        let pc = blocks.iter().filter_map(|b| if let Block::P(p) = b { Some(p) } else { None }).flat_map(|p| &p.ins).find_map(|i| if let Ins::Text { pc, .. } = i { Some(pc) } else { None })?;
        let mut o = String::from("<style:text-properties");
        if let Some(f) = &pc.font {
            let _ = write!(o, " fo:font-family=\"{}\"", crate::slides::dom::xml_escape(f));
        }
        if let Some(z) = pc.size.filter(|z| z.is_finite() && *z > 0.) {
            let _ = write!(o, " fo:font-size=\"{}pt\"", z.min(1000.));
        }
        if pc.bold == Some(true) {
            o += " fo:font-weight=\"bold\"";
        }
        if pc.italic == Some(true) {
            o += " fo:font-style=\"italic\"";
        }
        o += "/>";
        Some(o)
    }
    fn glued(&self) -> &HashMap<u32, Shape> {
        &self.w.d.glued
    }
    fn chart(&mut self, i: usize) -> Option<String> {
        let c = self.charts.get(i).filter(|c| !c.xml.is_empty())?;
        self.w.charts.push((c.xml.clone(), c.styles.clone()));
        Some(super::super::charts::object(self.w.charts.len(), ""))
    }
    fn control(&mut self, kept: &str, middle: usize) -> Option<String> {
        let c = if self.w.in_styles { None } else { self.w.tied(kept, String::new()) };
        if c.is_none() {
            self.w.media_path(middle);
        }
        c
    }
    fn style(&mut self, properties: &str, inside: &str, top: bool, text: bool) -> String {
        // A shape that comes from `Frame` has the text of the document: styles, fields, lists.
        let parent = text.then_some("Frame");
        self.w.frame_style |= text;
        let around = if top { self.around.as_str() } else { "" };
        let body = format!("<style:graphic-properties {around}{properties}/>{inside}");
        self.w.pool().set("graphic", "gr", parent, "", &body)
    }
}

fn move_by(f: &mut Shape, dx: Emu, dy: Emu) {
    f.bbox.x = f.bbox.x.saturating_add(dx);
    f.bbox.y = f.bbox.y.saturating_add(dy);
    if let Kind::Group(v) = &mut f.kind {
        v.iter_mut().for_each(|h| move_by(h, dx, dy));
    }
}

/// What is kept of the control of a form.
fn control_of(f: &Shape) -> Option<&str> {
    f.extras.iter().find(|x| x.0 == crate::slides::extras::CONTROL).map(|x| x.1.as_str())
}

/// Pictures of a shape, and of which of them the size matters: those cropped or with areas.
fn pictures(f: &Shape, v: &mut Vec<(usize, bool)>) {
    if let Some(Fill::Image { middle, .. }) = &f.fill {
        v.push((*middle, false));
    }
    match &f.kind {
        // These see to their picture.
        Kind::Image { .. } if control_of(f).is_some() => {}
        Kind::Image { middle, clip } => v.push((*middle, clip.iter().any(|c| *c != 0.) || f.map.is_some())),
        Kind::Group(h) => h.iter().for_each(|h| pictures(h, v)),
        _ => {}
    }
}

/// A picture that is only cropped, turned, flipped or with a line around: what more its style has, and
/// the degrees. As a drawing LibreOffice does not crop it or flip it upside down, nor gives it a caption.
pub(super) fn plain_picture(f: &Figure, media: &[(String, Vec<u8>)]) -> Option<(Image, String, f64)> {
    let s = &f.shape;
    let Kind::Image { middle, clip } = &s.kind else { return None };
    let k = &s.look;
    if !matches!(s.fill, None | Some(Fill::Nothing)) || s.text.is_some() || s.clip.is_some() || s.object.is_some() || s.click.is_some() || k.shadow.is_some() || k.glow.is_some() || k.soft.is_some() || k.outline.is_some() {
        return None;
    }
    let mut turn = s.bbox.rot.rem_euclid(360.);
    let straight = |t: f64| !(0.01..=359.99).contains(&t);
    let mut flip = (s.bbox.fh, s.bbox.fv);
    let mut kept = f.kept.clone();
    kept.control = control_of(s).map(Into::into);
    // Turned in a line it goes as a drawing, which is not flipped upside down: this is the same.
    if f.anchor.is_none() && !straight(turn) && flip.1 {
        flip = (!flip.0, false);
        // How it was flipped in the file would go over it.
        kept.look.without(super::super::kept::MIRROR);
        turn = (turn + 180.) % 360.;
    }
    let drawing = f.anchor.is_none() && !straight(turn);
    let mut more = String::new();
    if let Some(l) = s.line.as_ref().filter(|l| l.color.is_some()) {
        // The dashes that the border of a picture may have; the others go as in a drawing.
        let dash = match l.dash {
            DashStyle::Solid => "solid",
            DashStyle::Dash if !drawing => "dashed",
            DashStyle::Point if !drawing => "dotted",
            _ => return None,
        };
        let c = l.color.filter(|c| c.alpha >= 1.)?;
        let (width, color) = (pt((l.width as f64 / PT).max(0.05) as f32), c.rgb & 0xFF_FFFF);
        let _ = if drawing { write!(more, " draw:stroke=\"solid\" svg:stroke-width=\"{width}\" svg:stroke-color=\"#{color:06x}\"") } else { write!(more, " fo:border=\"{width} {dash} #{color:06x}\"") };
    }
    if clip.iter().any(|c| *c != 0.) {
        let (w, h) = crate::sheets::natural(&media.get(*middle)?.1)?;
        let [l, t, r, b] = *clip;
        let v = [t * h, r * w, b * h, l * w].map(|v| pt(v as f32));
        let _ = write!(more, " fo:clip=\"rect({}, {}, {}, {})\"", v[0], v[1], v[2], v[3]);
    }
    match flip {
        (true, true) => more.push_str(" style:mirror=\"horizontal vertical\""),
        (true, false) => more.push_str(" style:mirror=\"horizontal\""),
        (false, true) => more.push_str(" style:mirror=\"vertical\""),
        _ => {}
    }
    if f.anchor.is_none() && f.room != [0.; 4] {
        let [t, r, b, l] = f.room.map(pt);
        let _ = write!(more, " fo:margin-top=\"{t}\" fo:margin-right=\"{r}\" fo:margin-bottom=\"{b}\" fo:margin-left=\"{l}\"");
    }
    let (width, height) = f.size();
    let mut anchor = f.anchor.clone();
    if let Some(c) = anchor.as_mut().and_then(|a| a.contour.as_mut()) {
        *c = Arc::new(c.uncropped(clip.map(|v| v as f32)));
    }
    let im = Image { middle: *middle, width, height, anchor, name: s.name.clone(), rise: 0., description: s.description.clone().unwrap_or_default(), washout: false, look: k.seen.clone(), signature: None, map: s.map.clone(), kept };
    Some((im, more, if straight(turn) { 0. } else { turn }))
}

impl Figure {
    /// Width and height, in points.
    pub fn size(&self) -> (f32, f32) {
        ((self.shape.bbox.w as f64 / PT) as f32, (self.shape.bbox.h as f64 / PT) as f32)
    }
}

impl OdtWriter<'_> {
    /// The fill of a text box that is more than a colour, now that it is so big.
    pub(super) fn fill_of(&mut self, s: &Shape, width: f32, height: f32) -> String {
        let mut all = std::mem::take(&mut self.drawings);
        if all.media.paths.is_empty() {
            all.media.paths = self.d.media.iter().map(|m| format!("Pictures/{}", m.0)).collect();
        }
        let mut used = vec![];
        pictures(s, &mut used);
        used.into_iter().for_each(|(m, _)| _ = self.media_path(m));
        let mut s = s.clone();
        (s.bbox.w, s.bbox.h) = ((width as f64 * PT) as Emu, (height as f64 * PT) as Emu);
        let fill = in_text::fill(&s, &mut all.definitions, &all.media);
        self.drawings = all;
        fill
    }

    fn text_of_shape(&mut self, blocks: &[Block]) -> String {
        let saved = (self.master_page.take(), self.brk.take());
        let mut b = String::new();
        self.blocks(blocks, &mut b);
        (self.master_page, self.brk) = saved;
        // LibreOffice leaves out a table that ends the text of a shape.
        if b.is_empty() || b.ends_with("</table:table>") {
            b.push_str("<text:p/>");
        }
        b
    }

    pub(super) fn figure(&mut self, f: &Figure, o: &mut String) {
        let d = self.d;
        if let Some((im, more, turn)) = plain_picture(f, &d.media) {
            self.picture(&im, &more, turn, o);
            return;
        }
        let mut all = std::mem::take(&mut self.drawings);
        if all.media.paths.is_empty() {
            all.media.paths = self.d.media.iter().map(|m| format!("Pictures/{}", m.0)).collect();
        }
        let mut used = vec![];
        pictures(&f.shape, &mut used);
        for (m, cropped) in used {
            self.media_path(m);
            if cropped {
                if let Some((w, h, dx, dy)) = self.d.media.get(m).and_then(|m| crate::slides::dimensions(&m.1)) {
                    let emu = |px: u32, dpi: f64| (px as f64 / dpi * 914_400.) as Emu;
                    all.media.sizes.insert(m, (emu(w, dx), emu(h, dy)));
                }
            }
        }
        let mut shape = f.shape.clone();
        let (w, h) = ((shape.bbox.w as f64 / PT) as f32, (shape.bbox.h as f64 / PT) as f32);
        let (x, y) = f.anchor.as_ref().map_or((0., 0.), |a| {
            let x = match a.h_align {
                Some(HAlign::Center) => (self.area.0 - w) / 2.,
                Some(HAlign::Right) => self.area.0 - w,
                Some(HAlign::Left) => 0.,
                None => a.x,
            };
            let y = match a.v_align {
                Some(VAlign::Center) => (self.area.1 - h) / 2.,
                Some(VAlign::Bottom) => self.area.1 - h,
                Some(VAlign::Top) => 0.,
                None => a.y,
            };
            (x, y)
        });
        let to = |v: f32| (v as f64 * PT).round() as Emu;
        let (dx, dy) = (to(x).saturating_sub(shape.bbox.x), to(y).saturating_sub(shape.bbox.y));
        move_by(&mut shape, dx, dy);
        let mut anchor = f.anchor.clone();
        // LibreOffice always finds the outline of a shape again: one that said its box keeps it.
        if let Some(a) = anchor.as_mut().filter(|a| a.contour.as_ref().is_some_and(|c| c.is_whole())) {
            a.contour = None;
        }
        let (mut around, mut attrs) = super::placement(anchor.as_ref());
        if f.anchor.is_none() && f.room != [0.; 4] {
            let [t, r, b, l] = f.room.map(pt);
            let _ = write!(around, " fo:margin-top=\"{t}\" fo:margin-right=\"{r}\" fo:margin-bottom=\"{b}\" fo:margin-left=\"{l}\"");
        }
        if let Some(k) = attrs.find(" svg:x=") {
            attrs.truncate(k);
        }
        if let Some(t) = super::word_kept::title(&f.kept.word).filter(|_| !shape.extras.iter().any(|x| x.0 == "title")) {
            shape.extras.push(("title".into(), t));
        }
        super::word_kept::frame_look_to_odf(&f.kept.word, &mut around);
        super::word_kept::frame_to_odf(&f.kept.word, &mut attrs);
        // The shape says its own title and size.
        for k in ["svg:title", "style:rel-width", "style:rel-height"] {
            super::super::kept::take(&mut attrs, k);
        }
        let _ = write!(attrs, " draw:z-index=\"{}\"", self.z_index(f.anchor.as_ref(), self.next_frame));
        self.next_frame += 1;
        // First what is inside: it can have shapes too, and all of them define things in one place.
        self.drawings = all;
        let written = f.texts.iter().map(|t| (t.0, self.text_of_shape(&t.1))).collect();
        let mut all = std::mem::take(&mut self.drawings);
        in_text::shape(o, &shape, &attrs, &mut all.definitions, &all.media, &mut Host { w: self, texts: &f.texts, written, charts: &f.charts, around });
        self.drawings = all;
    }
}
