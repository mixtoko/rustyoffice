//! Drawing shapes of a DOCX, read by the reader of presentations: `wps:wsp` and `wpg:wgp` are the
//! shapes and groups of a slide with other names. Their text is read as the rest of the document.
use super::*;
use crate::slides::model::{Fill, Kind, Link, Shape};
use crate::slides::read_pptx::in_text;

/// Most shapes of a group, and most depth.
const MAX_IN_GROUP: usize = 20_000;
const MAX_DEPTH: usize = 30;
/// Marks what the file itself calls a shape, until all of them have been read.
pub(super) const RAW: u32 = 1 << 31;

fn is_rich(n: &str) -> bool {
    matches!(n, "a:gradFill" | "a:blipFill" | "a:pattFill")
}
/// Whether it has more than a colour.
pub(super) fn has_rich_fill(w: &E) -> bool {
    w.child("wps:spPr").is_some_and(|sp| sp.elems().any(|x| is_rich(&x.n)))
}

/// A text box as such: a rectangle without anything that a frame of ODF cannot have.
pub(super) fn is_text_box(w: &E) -> bool {
    // WordArt: the text is the drawing.
    if w.path(&["wps:bodyPr", "a:prstTxWarp"]).is_some_and(|t| t.attr("prst").is_some_and(render::fontwork::is_warp)) {
        return false;
    }
    let Some(sp) = w.child("wps:spPr") else { return true };
    // A shape that nobody has written in is still a shape: only a text box says that it is one.
    let nothing = |t: &E| t.elems().all(|p| p.n == "w:p" && p.elems().all(|x| x.n == "w:pPr"));
    let said = w.child("wps:cNvSpPr").and_then(|c| c.attr("txBox")).is_some_and(|v| v != "0" && v != "false");
    let empty = !said && w.path(&["wps:txbx", "w:txbxContent"]).is_some_and(nothing);
    let plain_fill = sp.elems().all(|x| !(is_rich(&x.n) && !said) && x.n != "a:custGeom");
    let rect = sp.child("a:prstGeom").is_none_or(|g| g.attr("prst") == Some("rect"));
    let turned = sp.child("a:xfrm").is_some_and(|x| ["rot", "flipH", "flipV"].iter().any(|k| x.attr(k).is_some_and(|v| v != "0" && v != "false")));
    let dashed = sp.child("a:ln").is_some_and(|l| l.child("a:prstDash").is_some_and(|d| d.attr("val") != Some("solid")) || l.child("a:custDash").is_some());
    let theme = w.child("wps:style").is_some() || sp.elems().filter(|x| !is_rich(&x.n)).any(|x| x.find("a:schemeClr").is_some() || x.find("a:alpha").is_some());
    let vertical = w.child("wps:bodyPr").is_some_and(|b| b.attr("vert").is_some_and(|v| v != "horz") || b.attr("anchor").is_some_and(|a| a != "t"));
    let shadow = sp.child("a:effectLst").is_some_and(|e| e.elems().next().is_some());
    let tables = || w.path(&["wps:txbx", "w:txbxContent"]).is_some_and(|t| t.child("w:tbl").is_some());
    let linked = w.child("wps:linkedTxbx").is_some() || w.child("wps:txbx").is_some_and(|t| t.attr("id").is_some());
    rect && !turned && (linked || (plain_fill && !dashed && !theme && !vertical && !shadow && !empty) || tables())
}

/// The shape with the names of a slide; the text of each one is left apart, numbered.
fn slide<'e>(e: &'e E, texts: &mut Vec<(u32, &'e E, &'e E)>, own: &mut Vec<(u32, u32)>, n: &mut u32, lost: &mut bool, depth: usize) -> Option<E> {
    *n += 1;
    let number = *n;
    if *n as usize > MAX_IN_GROUP || depth > MAX_DEPTH {
        *lost = true;
        return None;
    }
    let new = |n: &str, h: Vec<H>| E { n: n.into(), a: vec![], h };
    let mut id = |e: Option<&E>| {
        own.extend(e.and_then(|e| e.attr("id")?.parse().ok()).map(|i: u32| (i, number)));
        let mut a = vec![("id".to_string(), number.to_string())];
        a.extend(e.into_iter().flat_map(|e| &e.a).filter(|x| matches!(x.0.as_str(), "name" | "descr" | "ro:control")).cloned());
        H::E(E { n: "p:cNvPr".into(), a, h: vec![] })
    };
    match e.n.as_str() {
        "wpg:wgp" | "wpg:grpSp" => {
            let mut r = new("p:grpSp", vec![H::E(new("p:nvGrpSpPr", vec![id(e.child("wpg:cNvPr"))]))]);
            for c in e.elems() {
                if c.is("wpg:grpSpPr") {
                    let mut c = c.clone();
                    c.n = "p:grpSpPr".into();
                    r.h.push(H::E(c));
                } else if let Some(c) = slide(c, texts, own, n, lost, depth + 1) {
                    r.h.push(H::E(c));
                }
            }
            Some(r)
        }
        "wps:wsp" => {
            let line = e.child("wps:cNvCnPr").is_some();
            let text = e.path(&["wps:txbx", "w:txbxContent"]);
            if let Some(t) = text {
                texts.push((number, t, e));
            }
            let mut r = new(if line && text.is_none() { "p:cxnSp" } else { "p:sp" }, vec![H::E(new("p:nvSpPr", vec![id(e.child("wps:cNvPr"))]))]);
            // What it is glued to, as the file calls it.
            if let (Some(c), Some(H::E(nv))) = (e.child("wps:cNvCnPr").filter(|c| c.elems().any(|x| x.n.ends_with("Cxn"))), r.h.first_mut()) {
                nv.h.push(H::E(E { n: "p:cNvCxnSpPr".into(), ..c.clone() }));
            }
            for (from, to) in [("wps:spPr", "p:spPr"), ("wps:style", "p:style")] {
                if let Some(c) = e.child(from) {
                    let mut c = c.clone();
                    c.n = to.into();
                    r.h.push(H::E(c));
                }
            }
            if text.is_some() {
                let mut body = e.child("wps:bodyPr").cloned().unwrap_or_default();
                body.n = "a:bodyPr".into();
                // A WordArt is painted as its letters are: the first that say how.
                let warp = body.child("a:prstTxWarp").is_some();
                let rpr = text.into_iter().flat_map(|t| t.children("w:p")).flat_map(|p| p.children("w:r")).filter_map(|r| r.child("w:rPr")).find(|r| r.child("w14:textFill").is_some() || r.child("w:color").is_some());
                let mut paint = rpr.filter(|_| warp).map(crate::slides::fontwork::dml_of_word).unwrap_or_default();
                // Letters that say no colour are black, and not hollow.
                if warp && !paint.iter().any(|h| matches!(h, H::E(f) if f.n.ends_with("Fill"))) {
                    let black = E { n: "a:srgbClr".into(), a: vec![("val".into(), "000000".into())], h: vec![] };
                    let after = paint.iter().take_while(|h| matches!(h, H::E(l) if l.is("a:ln"))).count();
                    paint.insert(after, H::E(new("a:solidFill", vec![H::E(black)])));
                }
                let sign = new("a:p", vec![H::E(new("a:r", vec![H::E(new("a:rPr", paint)), H::E(new("a:t", vec![H::T("x".into())]))]))]);
                r.h.push(H::E(new("p:txBody", vec![H::E(body), H::E(sign)])));
            }
            Some(r)
        }
        "pic:pic" => {
            let mut r = e.clone();
            for h in &mut r.h {
                if let H::E(c) = h {
                    if c.is("pic:nvPicPr") {
                        *c = new("p:nvPicPr", vec![id(c.child("pic:cNvPr"))]);
                    }
                }
            }
            Some(r)
        }
        "mc:AlternateContent" => choose(e, |_| false)?.elems().find_map(|c| slide(c, texts, own, n, lost, depth + 1)),
        "wpg:graphicFrame" if e.path(&["a:graphic", "a:graphicData"]).is_some_and(|g| g.child("c:chart").is_some()) => {
            let mut r = new("p:graphicFrame", vec![H::E(new("p:nvGraphicFramePr", vec![id(e.child("wpg:cNvPr"))]))]);
            for (from, to) in [("wpg:xfrm", "p:xfrm"), ("a:graphic", "a:graphic")] {
                if let Some(c) = e.child(from) {
                    let mut c = c.clone();
                    c.n = to.into();
                    r.h.push(H::E(c));
                }
            }
            Some(r)
        }
        "wpg:graphicFrame" | "wpg:contentPart" | "w14:contentPart" => {
            *lost = true;
            None
        }
        _ => None,
    }
}

/// A drawing canvas as the group of what is in it, and of the rectangle that it is if it is seen.
pub(super) fn canvas(c: &E, size: (f32, f32)) -> E {
    let new = |n: &str, h: Vec<H>| E { n: n.into(), a: vec![], h };
    let pair = |n: &str, k: [&str; 2], v: (f32, f32)| H::E(E { n: n.into(), a: vec![(k[0].into(), emu(v.0)), (k[1].into(), emu(v.1))], h: vec![] });
    fn emu(v: f32) -> String {
        ((v as f64 * 12_700.) as i64).to_string()
    }
    let (off, ext) = (["x", "y"], ["cx", "cy"]);
    let place = |group: bool| {
        let mut v = vec![pair("a:off", off, (0., 0.)), pair("a:ext", ext, size)];
        if group {
            v.extend([pair("a:chOff", off, (0., 0.)), pair("a:chExt", ext, size)]);
        }
        H::E(new("a:xfrm", v))
    };
    let mut g = new("wpg:wgp", vec![H::E(new("wpg:grpSpPr", vec![place(true)]))]);
    let fill = c.child("wpc:bg").and_then(|b| b.elems().find(|x| x.n.ends_with("Fill") && !x.is("a:noFill")));
    let line = c.path(&["wpc:whole", "a:ln"]).filter(|l| l.elems().any(|x| x.n.ends_with("Fill") && !x.is("a:noFill")));
    if fill.is_some() || line.is_some() {
        let rect = E { n: "a:prstGeom".into(), a: vec![("prst".into(), "rect".into())], h: vec![] };
        let mut v = vec![place(false), H::E(rect), H::E(fill.cloned().unwrap_or_else(|| new("a:noFill", vec![])))];
        v.extend(line.cloned().map(H::E));
        g.h.push(H::E(new("wps:wsp", vec![H::E(new("wps:cNvSpPr", vec![])), H::E(new("wps:spPr", v)), H::E(new("wps:bodyPr", vec![]))])));
    }
    for x in c.elems().filter(|x| !matches!(x.n.as_str(), "wpc:bg" | "wpc:whole")) {
        let mut x = x.clone();
        if x.is("wpc:graphicFrame") {
            x.n = "wpg:graphicFrame".into();
        }
        g.h.push(H::E(x));
    }
    g
}

/// The part of the box of a group that has nothing: top, right, bottom and left, in points. Read, a
/// group is as big as what it has inside, as in ODF.
fn empty_room(e: &E, b: &crate::slides::model::Rect) -> [f32; 4] {
    let x = e.path(&["wpg:grpSpPr", "a:xfrm"]).filter(|x| x.attr("rot").is_none_or(|r| r == "0"));
    let n = |c: &str, k: &str| x?.child(c)?.attr(k)?.parse::<i64>().ok();
    let (Some(ox), Some(oy), Some(w), Some(h)) = (n("a:off", "x"), n("a:off", "y"), n("a:ext", "cx"), n("a:ext", "cy")) else { return [0.; 4] };
    let far = |a: i64, b: i64| a.saturating_add(b);
    // Less than a tenth of a point is of rounding.
    [b.y.saturating_sub(oy), far(ox, w).saturating_sub(far(b.x, b.w)), far(oy, h).saturating_sub(far(b.y, b.h)), b.x.saturating_sub(ox)].map(|v| (v as f64 / crate::slides::model::PT) as f32).map(|v| if v > 0.1 { v.min(2000.) } else { 0. })
}

impl L<'_, '_> {
    /// A rectangle with the fill of a text box.
    pub(super) fn fill_of(&mut self, w: &E, size: (f32, f32)) -> Option<Box<crate::slides::model::Shape>> {
        let bare = E { n: "wps:wsp".into(), a: vec![], h: vec![H::E(w.child("wps:spPr")?.clone())] };
        match self.figure(&bare, size, None, "", String::new())? {
            Ins::Figure(f) if f.shape.fill.is_some() => Some(Box::new(f.shape)),
            _ => None,
        }
    }

    /// Writer has no pictures cut to a shape nor with other effects, but shapes filled with one: with what
    /// is seen of it, since they do not crop it nor change its colours.
    pub(super) fn cut_to_shape(&mut self, s: &mut Shape, props: Option<&E>) {
        use ooxml::picture::{Look, Tone};
        let Kind::Image { middle, clip } = s.kind else { return };
        let shaped = s.look.outline.is_some() || s.look.shadow.is_some() || s.look.glow.is_some() || s.look.soft.is_some() || s.look.mirror.is_some() || props.is_some_and(|p| p.child("a:custGeom").is_some());
        // Only pictures have areas, and these are worth more.
        if shaped && s.map.is_some() {
            self.doc.warn(&crate::slides::effects_lost());
        }
        let shaped = shaped && s.map.is_none();
        let two = matches!(s.look.seen.tone, Tone::Two(..));
        if !shaped && !two {
            return;
        }
        // Of a picture that stays as such, the rest can be said.
        let (clip, seen) = if shaped { (clip.map(|v| v as f32), Look { clear: None, ..s.look.seen }) } else { ([0.; 4], Look { tone: s.look.seen.tone, ..Look::default() }) };
        let mut middle = middle;
        if clip != [0.; 4] || !seen.is_plain() {
            // One that is used many times the same way is made only once.
            let key = format!("\0{middle} {clip:?} {seen:?}");
            middle = match self.media.get(&key) {
                Some(m) => *m,
                None => {
                    let Some(m) = self.doc.media.get(middle) else { return };
                    let Some(b) = self.clearing.seen(&m.1, clip, render::look::Filter::of(&m.1, &seen)) else { return };
                    self.doc.media.push((format!("imagen{}.png", self.doc.media.len() + 1), b));
                    self.media.insert(key, self.doc.media.len() - 1);
                    self.doc.media.len() - 1
                }
            };
        }
        if !shaped {
            s.look.seen.tone = Tone::Color;
            if let Kind::Image { middle: m, .. } = &mut s.kind {
                *m = middle;
            }
            return;
        }
        s.look.seen = Look::default();
        let own = props.and_then(|p| p.child("a:custGeom")).and_then(super::super::formulas::node);
        s.kind = match own {
            Some(g) => {
                let guides = render::geometry::sized_guides(&g, s.bbox.w as f32, s.bbox.h as f32);
                Kind::Custom(crate::slides::read_pptx::paths(&g, &guides))
            }
            None => {
                let (prst, aj) = s.look.outline.take().unwrap_or_else(|| ("rect".into(), vec![]));
                Kind::Geom { prst, aj }
            }
        };
        s.fill = Some(Fill::Image { middle, tile: None, alpha: 1. });
        s.extras.push((crate::slides::extras::PICTURE.into(), "1".into()));
    }
    /// The colour that the style of a shape gives to its letters, on those that say none.
    pub(super) fn letters_of(&mut self, w: &E, blocks: &mut [Block]) {
        let Some(f) = w.path(&["wps:style", "a:fontRef"]) else { return };
        let own = f.child("a:srgbClr").and_then(|c| c.attr("val")).filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit())).map(|v| v.to_ascii_uppercase());
        // Black is what they are without it.
        if let Some(c) = own.or_else(|| self.theme_color(f)).filter(|c| c != "000000") {
            self.dress_text(&PropP::default(), &PropC { color: Some(c), ..Default::default() }, blocks);
        }
    }
    /// A shape or group: `e` is `wps:wsp` or `wpg:wgp`.
    pub(super) fn figure(&mut self, e: &E, size: (f32, f32), anchor: Option<Anchor>, name: &str, description: String) -> Option<Ins> {
        let (mut texts, mut names, mut n, mut lost) = (vec![], vec![], 0, false);
        let mut tree = slide(e, &mut texts, &mut names, &mut n, &mut lost, 0)?;
        // Without a box of its own, it is that of the drawing.
        let points = |v: f32| ((v as f64 * 12_700.) as i64).to_string();
        for p in tree.h.iter_mut().filter_map(|h| if let H::E(c) = h { Some(c) } else { None }).filter(|c| c.is("p:spPr") && c.child("a:xfrm").is_none()) {
            let ext = E { n: "a:ext".into(), a: vec![("cx".into(), points(size.0)), ("cy".into(), points(size.1))], h: vec![] };
            p.h.insert(0, H::E(E { n: "a:xfrm".into(), a: vec![], h: vec![H::E(ext)] }));
        }
        if lost {
            self.doc.warn("Alguna forma de un grupo no se guarda en ODT.");
        }
        let node = super::super::formulas::node(&E { n: "p:spTree".into(), a: vec![], h: vec![H::E(tree)] })?;
        let (whole, loses) = (e.is("pic:pic"), node.children.iter().any(crate::slides::look::loses));
        if self.shapes.is_none() {
            let theme = self.theme_path.clone().and_then(|p| self.q.xml(&p).ok());
            self.shapes = in_text::Shapes::new(self.bytes, theme);
        }
        let rels = &self.rels;
        let s = self.shapes.as_mut()?;
        let read = s.read(node, &|id| rels.get(id).map(|r| (r.target.clone(), r.external)));
        let notes = s.warnings();
        let charts = s.charts().into_iter().map(Chart::from).collect();
        for w in notes.into_iter().filter(|w| !(whole && crate::slides::only_in_slides(w, loses))) {
            let mut c = w.chars();
            let w: String = c.next().into_iter().flat_map(|f| f.to_uppercase()).chain(c).chain(['.']).collect();
            self.doc.warn(&w);
        }
        let Some(mut shape) = read else {
            self.doc.warn("Alguna forma de dibujo no se guarda en ODT.");
            return None;
        };
        // The pictures, each with its index in the document.
        let mut used = std::collections::BTreeSet::new();
        let seen = std::cell::RefCell::new(&mut used);
        super::super::odt_read::remap(&mut shape, &|i| {
            seen.borrow_mut().insert(i);
            i
        });
        let mut own = HashMap::new();
        for i in used {
            let Some(path) = self.shapes.as_ref().and_then(|s| s.medium(i)).map(String::from) else { continue };
            if let Some(b) = self.shapes.as_mut().filter(|_| !self.media.contains_key(&path)).and_then(|s| s.made(&path)) {
                self.add_medium(path.clone(), b);
            }
            if let Some(m) = self.medium_at(path) {
                own.insert(i, m);
            }
        }
        super::super::odt_read::remap(&mut shape, &|i| own.get(&i).copied().unwrap_or(usize::MAX));
        // Another picture in the place of a control is only that.
        let media = &self.doc.media;
        super::super::odt_read::each(&mut shape, &mut |f| {
            let ours = matches!(f.kind, crate::slides::model::Kind::Image { middle, .. } if media.get(middle).is_some_and(|m| super::super::controls::is_picture(&m.1)));
            f.extras.retain(|x| ours || x.0 != crate::slides::extras::CONTROL);
        });
        shape.name = name.to_string();
        shape.description = Some(description).filter(|d| !d.is_empty());
        // Its numbers go after those of the shapes before.
        let before = self.numbered;
        self.numbered = before.saturating_add(n).min(RAW / 2);
        names.extend(self.number.take().map(|i| (i, 1)));
        let mut mine = HashMap::new();
        for (i, k) in names {
            self.numbers.entry(i).or_insert(before + k);
            mine.entry(i).or_insert(before + k);
        }
        let (mut with_text, mut joined) = (vec![], false);
        super::super::odt_read::each(&mut shape, &mut |f| {
            // In this one or, if it is not, in the rest of the document.
            let there = |id: u32| mine.get(&id).copied().unwrap_or(id | RAW);
            f.link = f.link.map(|l| Link { begin: l.begin.map(|e| (there(e.0), e.1)), end: l.end.map(|e| (there(e.0), e.1)) });
            joined |= f.link.is_some();
            if let Some(t) = &mut f.text {
                t.paragraphs.clear();
                with_text.extend(f.id);
            }
            f.id = f.id.map(|i| before + i);
        });
        self.joined |= joined;
        let fields = std::mem::take(&mut self.fields);
        let texts = with_text
            .into_iter()
            .filter_map(|i| {
                let (_, t, of) = texts[texts.binary_search_by_key(&i, |t| t.0).ok()?];
                let mut b = self.blocks(t);
                self.letters_of(of, &mut b);
                Some((before + i, b))
            })
            .collect();
        self.fields = fields;
        let mut room = empty_room(e, &shape.bbox);
        let mut anchor = anchor;
        if let Some(a) = &mut anchor {
            let [top, right, bottom, left] = std::mem::take(&mut room);
            a.x += if a.h_align.is_none() { left } else { 0. };
            a.y += if a.v_align.is_none() { top } else { 0. };
            a.margin = [a.margin[0] + top, a.margin[1] + bottom, a.margin[2] + left, a.margin[3] + right];
        }
        Some(Ins::Figure(Box::new(Figure { shape, charts, texts, anchor, room, kept: Default::default() })))
    }
}
