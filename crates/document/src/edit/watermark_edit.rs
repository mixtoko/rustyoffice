//! The picture watermark: in every header, behind the text, centred on the page, as Word writes it.
use super::*;

/// A picture for the watermark.
pub struct PictureWatermark {
    pub bytes: Vec<u8>,
    /// `png`, `jpg`, `gif` or `bmp`.
    pub ext: &'static str,
    /// Size in pixels.
    pub width: u32,
    pub height: u32,
    /// Lighter, as Word's "washout".
    pub washout: bool,
}

impl Editor {
    /// Puts a picture as the watermark of the whole document (taking away any other); `None`
    /// takes away the watermark, whichever it is.
    pub fn set_picture_watermark(&mut self, sel: Selection, pic: Option<PictureWatermark>) -> R<Selection> {
        // Any watermark goes away first; a header is made if there is none.
        self.watermark(sel, None)?;
        let Some(pic) = pic else { return Ok(sel) };
        let mut new = None;
        if self.doc.sections.first().is_some_and(|s| s.headers[0].is_none()) {
            new = Some(self.empty_story(false)?);
        }
        let first = self.first_section();
        if let Some(rel) = &new {
            self.in_section((first, first), |e, s| {
                let x = e.xml(&format!("<w:headerReference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"default\" r:id=\"{rel}\"/>"));
                s.children.insert(0, Child::E(x));
                Ok(())
            })?;
        }
        let parts = self.header_parts();
        // As big as fits the text area, keeping its shape.
        let s = self.doc.sections.first();
        let (aw, ah) = s.map_or((451., 648.), |s| (s.width - s.margin[1] - s.margin[3], s.height - s.margin[0] - s.margin[2]));
        let (pw, ph) = (pic.width.max(1) as f32, pic.height.max(1) as f32);
        let k = (aw.max(36.) / pw).min(ah.max(36.) / ph);
        let (w, h) = (pw * k, ph * k);
        let mime = if pic.ext == "jpg" { "image/jpeg".to_string() } else { format!("image/{}", pic.ext) };
        let mut rels = vec![];
        self.q.refresh();
        for &i in &parts {
            let from = self.others[i].name.clone();
            let dir = from.rsplit_once('/').map_or("word", |d| d.0).to_string();
            let n = (1..).find(|n| !self.q.exists(&format!("{dir}/media/watermark{n}.{}", pic.ext))).unwrap_or(1);
            let rel = ooxml::parts::add_part(&mut self.q, &from, &format!("{dir}/media/watermark{n}.{}", pic.ext), pic.bytes.clone(), "image", &mime).map_err(err)?;
            rels.push((i, rel));
        }
        let wash = if pic.washout { " gain=\"19661f\" blacklevel=\"22938f\"" } else { "" };
        self.step(sel, false, |e| {
            for (n, (k, rel)) in rels.into_iter().enumerate() {
                let run = e.xml(&format!(
                    "<w:r><w:rPr><w:noProof/></w:rPr><w:pict xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<v:shapetype id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\" o:preferrelative=\"t\" path=\"m@4@5l@4@11@9@11@9@5xe\" filled=\"f\" stroked=\"f\"><v:stroke joinstyle=\"miter\"/><v:path o:extrusionok=\"f\" gradientshapeok=\"t\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" aspectratio=\"t\"/></v:shapetype>\
<v:shape id=\"WordPictureWatermark{}\" o:spid=\"_x0000_s{}\" type=\"#_x0000_t75\" style=\"position:absolute;margin-left:0;margin-top:0;width:{w:.1}pt;height:{h:.1}pt;z-index:-251657216;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\" o:allowincell=\"f\"><v:imagedata r:id=\"{rel}\" o:title=\"\"{wash}/></v:shape></w:pict></w:r>",
                    n + 1,
                    3049 + n
                ));
                let root = &e.others[k].tree.root;
                let id = root.id;
                let p = root.elems().find(|x| x.is("p")).map(|p| (p.id, p.children.iter().position(|h| matches!(h, Child::E(x) if !x.is("pPr"))).unwrap_or(p.children.len())));
                match p {
                    Some((id, i)) => e.subst(id, i, 0, vec![Child::E(run)]),
                    None => {
                        let mut p = e.e("p", &[]);
                        p.children.push(Child::E(run));
                        e.subst(id, 0, 0, vec![Child::E(p)]);
                    }
                }
            }
            Ok(sel)
        })?;
        // One step to undo, with the removal and the new header.
        self.merge_undo_steps();
        if new.is_some() {
            self.merge_undo_steps();
        }
        Ok(sel)
    }

    /// Whether the document has a picture watermark, and if it is washed out.
    pub fn picture_watermark(&self) -> Option<bool> {
        let mut r = None;
        for s in &self.doc.sections {
            for z in s.headers.iter().flatten() {
                paragraphs(z, &mut |p| {
                    for t in &p.chunks {
                        if let RunContent::Object(o) = &t.content {
                            match &o.drawing {
                                Drawing::Washout(_) if o.anchor.as_ref().is_some_and(|a| a.behind) => r = r.or(Some(true)),
                                Drawing::Image { .. } if o.anchor.as_ref().is_some_and(|a| a.behind) => r = r.or(Some(false)),
                                _ => {}
                            }
                        }
                    }
                });
            }
        }
        r
    }
}
