//! What floats: pictures, text boxes, shapes and groups, as `\shp` with the properties of
//! OfficeArt by name.
use super::*;
use crate::slides::model::{self as drawing, ArrowHead, Cmd, DashStyle, Fill, Kind, Path, Shape, TextAnchor};

/// The shapes with a number in OfficeArt that need nothing else to be drawn alike.
const NUMBERS: [(&str, u16); 63] = [
    ("rect", 1), ("roundRect", 2), ("ellipse", 3), ("diamond", 4), ("triangle", 5), ("rtTriangle", 6), ("parallelogram", 7), ("hexagon", 9), ("octagon", 10), ("plus", 11), ("star5", 12),
    ("rightArrow", 13), ("homePlate", 15), ("cube", 16), ("plaque", 21), ("can", 22), ("chevron", 55), ("noSmoking", 57), ("star8", 58), ("star16", 59), ("star32", 60),
    ("foldedCorner", 65), ("leftArrow", 66), ("downArrow", 67), ("upArrow", 68), ("leftRightArrow", 69), ("upDownArrow", 70), ("lightningBolt", 73), ("heart", 74), ("bevel", 84),
    ("leftBracket", 85), ("rightBracket", 86), ("leftBrace", 87), ("rightBrace", 88), ("star24", 92), ("smileyFace", 96),
    ("flowChartProcess", 109), ("flowChartDecision", 110), ("flowChartInputOutput", 111), ("flowChartPredefinedProcess", 112), ("flowChartInternalStorage", 113), ("flowChartDocument", 114),
    ("flowChartMultidocument", 115), ("flowChartTerminator", 116), ("flowChartPreparation", 117), ("flowChartManualInput", 118), ("flowChartManualOperation", 119), ("flowChartConnector", 120),
    ("flowChartPunchedCard", 121), ("flowChartPunchedTape", 122), ("flowChartSummingJunction", 123), ("flowChartOr", 124), ("flowChartCollate", 125), ("flowChartSort", 126), ("flowChartExtract", 127),
    ("flowChartMerge", 128), ("flowChartOnlineStorage", 130), ("flowChartMagneticTape", 131), ("flowChartMagneticDisk", 132), ("flowChartMagneticDrum", 133), ("flowChartDisplay", 134), ("flowChartDelay", 135),
    ("flowChartOffpageConnector", 177),
];
const MAX_POINTS: usize = 30_000;

pub fn raw(name: &str, value: &str) -> String {
    format!("{{\\sp{{\\sn {name}}}{{\\sv {value}}}}}")
}
pub fn property(name: &str, value: i64) -> String {
    raw(name, &value.to_string())
}
pub fn words(name: &str, value: &str) -> String {
    let mut o = String::new();
    escape(value, &mut o);
    raw(name, &o)
}
/// A colour `RRGGBB` as OfficeArt has it: blue first.
pub fn bgr(c: &str) -> i64 {
    let v = i64::from_str_radix(c, 16).unwrap_or(0);
    (v & 255) << 16 | v & 0xFF00 | v >> 16 & 255
}
fn rgb(c: &drawing::Color) -> i64 {
    bgr(&format!("{:06X}", c.rgb & 0xFF_FFFF))
}
fn fixed(v: f64) -> i64 {
    (v * 65_536.).round() as i64
}
/// What says that it is hidden, if it is.
pub(super) fn unseen(w: &crate::text::word_kept::WordKept) -> &'static str {
    if crate::text::word_kept::is_hidden(w) { "{\\sp{\\sn fHidden}{\\sv 1}}" } else { "" }
}
/// EMU to twips.
fn twips(v: i64) -> i64 {
    (v as f64 / 635.).round() as i64
}

/// The order in which what a paragraph has is written. With a text box after a floating picture,
/// LibreOffice reads one line more than there is, and what hangs from the paragraph goes down with
/// it: those boxes go before the picture. Which one is on top is said apart.
pub fn order(ins: &[Ins]) -> Vec<usize> {
    let mut o: Vec<usize> = (0..ins.len()).collect();
    let floats = |i: &Ins| match i {
        Ins::Image(m) => m.anchor.is_some(),
        Ins::Figure(f) => f.anchor.is_some() && matches!(f.shape.kind, Kind::Image { .. }),
        _ => false,
    };
    // Those placed from the letter where they are stay with it, and those whose depth is their order.
    let moves = |a: &Option<Anchor>| a.as_ref().is_some_and(|a| a.rel_h != RelH::Character && a.rel_v != RelV::Line && a.depth.is_some());
    let boxed = |i: &Ins| match i {
        Ins::TextBox(b) => moves(&b.anchor),
        Ins::Figure(f) => !f.texts.is_empty() && moves(&f.anchor),
        _ => false,
    };
    // Links, fields of forms and changes that are open, and where the outermost began.
    let (mut open, mut began) = (0usize, 0);
    let mut before: Option<usize> = None;
    for (k, i) in ins.iter().enumerate() {
        match i {
            Ins::LinkStart(_) | Ins::FormStart(_) | Ins::ChangeStart { .. } => {
                if open == 0 {
                    began = k;
                }
                open += 1;
            }
            Ins::LinkEnd | Ins::FormEnd | Ins::ChangeEnd(_) => open = open.saturating_sub(1),
            // It would be on another page.
            Ins::Break(Break::Page | Break::Column, _) => before = None,
            i if before.is_none() && floats(i) => before = Some(if open > 0 { began } else { k }),
            i if open == 0 && boxed(i) => {
                if let Some(b) = &mut before {
                    // Nothing before `b` has moved: it is still in its place.
                    let x = o.remove(k);
                    o.insert(*b, x);
                    *b += 1;
                }
            }
            _ => {}
        }
    }
    o
}

impl RtfWriter<'_> {
    /// Something anchored: its size in points, its name, its alternative text, the properties of
    /// what it is and its text.
    pub(super) fn shape(&mut self, a: &Anchor, size: (f32, f32), name: &str, alt: &str, more: &str, text: Option<&str>) {
        let x = self.placed(Some(a), size, false, name, alt, more);
        let changed = self.changed();
        let text = text.map(|t| format!("{{\\shptxt {t}}}")).unwrap_or_default();
        let _ = write!(self.o, "{{{changed}{{\\shp{{\\*\\shpinst{x}{text}}}}}}}");
    }
    /// Place and wrapping. Without an anchor, where the letter is.
    fn placed(&mut self, a: Option<&Anchor>, (w, h): (f32, f32), turned: bool, name: &str, alt: &str, more: &str) -> String {
        self.shapes += 1;
        // A tall one leaves nothing at its sides, as in a line of its own.
        let fitting = if h > 40. { Wrap::TopAndBottom } else { Wrap::Square };
        let inline = Anchor { x: 0., y: 0., rel_h: RelH::Character, rel_v: RelV::Line, h_align: None, v_align: None, fitting, side: WrapSide::Both, margin: [0.; 4], depth: None, contour: None };
        let mut a = a.unwrap_or(&inline).clone().on_paper(&self.page, (w, h));
        // In a header, LibreOffice takes the margins of the page as those of the header: a watermark went
        // up. With the same one above and below, their middle is that of the page.
        let m = self.page.margin;
        if self.apart_from_text && a.rel_v == RelV::Margin && a.v_align == Some(VAlign::Center) && (m[0] - m[2]).abs() < 0.05 {
            a.rel_v = RelV::Page;
        }
        let a = &a;
        // One on its side says the place it takes, around the same centre.
        let (x, y) = if turned { (a.x + (w - h) / 2., a.y + (h - w) / 2.) } else { (a.x, a.y) };
        let (w, h) = if turned { (h, w) } else { (w, h) };
        // Aligned, the place too: not everybody reads the alignment.
        let p = &self.page;
        let part = |k: usize, all: f32, own: f32| (all - own) * k as f32 / 2.;
        let across = match a.rel_h {
            RelH::Page => p.width,
            _ if p.columns > 1 && a.rel_h != RelH::Margin => (p.width - p.margin[1] - p.margin[3] - p.column_gap * (p.columns - 1) as f32) / p.columns as f32,
            _ => p.width - p.margin[1] - p.margin[3],
        };
        let down = match a.rel_v {
            RelV::Page => p.height,
            RelV::Margin => p.height - p.margin[0] - p.margin[2],
            _ => 0.,
        };
        let x = a.h_align.map_or(x, |k| part(match k { HAlign::Left => 0, HAlign::Center => 1, HAlign::Right => 2 }, across, w));
        let y = a.v_align.map_or(y, |k| if down > 0. { part(match k { VAlign::Top => 0, VAlign::Center => 1, VAlign::Bottom => 2 }, down, h) } else { 0. });
        let (l, t) = (tw(x), tw(y));
        self.corner = (l, t);
        let z = a.depth.and_then(|d| self.depths.get(&d)).copied().unwrap_or(self.shapes);
        let mut o = format!("\\shpleft{l}\\shptop{t}\\shpright{}\\shpbottom{}\\shpfhdr0", l + tw(w), t + tw(h));
        let (bh, ph) = match a.rel_h {
            RelH::Page => ("page", 1),
            RelH::Margin => ("margin", 0),
            RelH::Column => ("column", 2),
            _ => ("column", 3),
        };
        let (bv, pv) = match a.rel_v {
            RelV::Page => ("page", 1),
            RelV::Margin => ("margin", 0),
            RelV::Paragraph => ("para", 2),
            _ => ("para", 3),
        };
        let wrap = match a.fitting {
            Wrap::Square => 2,
            Wrap::TopAndBottom => 1,
            Wrap::Behind | Wrap::InFront => 3,
        };
        // Said when nothing goes at the sides, it is taken as if something did.
        let side = match a.side {
            _ if wrap != 2 => "",
            WrapSide::Both => "\\shpwrk0",
            WrapSide::Left => "\\shpwrk1",
            WrapSide::Right => "\\shpwrk2",
            WrapSide::Largest => "\\shpwrk3",
        };
        let behind = a.fitting == Wrap::Behind;
        let _ = write!(o, "\\shpbx{bh}\\shpbxignore\\shpby{bv}\\shpbyignore\\shpwr{wrap}{side}\\shpfblwtxt{}\\shpz{z}\\shplid{}", behind as u8, 1025 + self.shapes);
        o += &property("posrelh", ph);
        o += &property("posrelv", pv);
        if let Some(k) = a.h_align {
            o += &property("posh", match k { HAlign::Left => 1, HAlign::Center => 2, HAlign::Right => 3 });
        }
        if let Some(k) = a.v_align {
            o += &property("posv", match k { VAlign::Top => 1, VAlign::Center => 2, VAlign::Bottom => 3 });
        }
        for (k, v) in ["dyWrapDistTop", "dyWrapDistBottom", "dxWrapDistLeft", "dxWrapDistRight"].iter().zip(a.margin) {
            o += &property(k, emu(v));
        }
        o += &property("fBehindDocument", behind as i64);
        o += &property("fLayoutInCell", 1);
        if !name.is_empty() {
            o += &words("wzName", name);
        }
        if !alt.is_empty() {
            o += &words("wzDescription", alt);
        }
        o + more
    }

    pub(super) fn text_box(&mut self, b: &TextBox) {
        let text = self.story(|w| w.blocks(&b.blocks, End::Par));
        let mut p = property("shapeType", 202) + unseen(&b.kept.word);
        if let Some(s) = &b.fill {
            p += &self.fill(s.fill.as_ref());
        } else {
            p += &property("fFilled", b.background.is_some() as i64);
            if let Some(c) = &b.background {
                p += &property("fillColor", bgr(c));
            }
        }
        p += &property("fFitShapeToText", b.grows as i64);
        p += &property("fLine", b.border.is_some() as i64);
        if let Some(l) = &b.border {
            p += &property("lineColor", bgr(&l.color));
            p += &property("lineWidth", emu(l.width));
        }
        let x = self.placed(b.anchor.as_ref(), (b.width, b.height), false, "", "", &p);
        let changed = self.changed();
        let _ = write!(self.o, "{{{changed}{{\\shp{{\\*\\shpinst{x}{{\\shptxt {text}}}}}}}}}");
    }

    /// Text that is a shape.
    pub(super) fn label(&mut self, l: &Label) {
        self.shapes += 1;
        let name = if l.watermark { format!("PowerPlusWaterMarkObject{}", self.shapes) } else { String::new() };
        let turn = (-l.rotation as f64).rem_euclid(360.);
        let mut p = property("shapeType", 136) + &property("rotation", fixed(turn)) + &words("gtextUNICODE", &l.text) + &words("gtextFont", &l.font);
        p += &property("gtextSize", 65_536);
        p += &property("fGtext", 1);
        p += &property("fFilled", 1);
        p += &property("fillColor", bgr(&l.color));
        p += &property("fillOpacity", fixed(l.opacity.clamp(0., 1.) as f64));
        p += &property("fLine", 0);
        let swapped = on_its_side(turn);
        let x = self.placed(l.anchor.as_ref(), (l.width, l.height), swapped, &name, "", &p);
        let _ = write!(self.o, "{{\\shp{{\\*\\shpinst{x}}}}}");
    }

    pub(super) fn figure(&mut self, f: &Figure) {
        let s = &f.shape;
        if let (Kind::Image { middle, clip }, None, true) = (&s.kind, &f.anchor, s.bbox.rot.abs() < 0.01 && !s.bbox.fh && !s.bbox.fv) {
            return self.cropped(*middle, clip, s);
        }
        let size = (s.bbox.w as f32 / 12_700., s.bbox.h as f32 / 12_700.);
        let mut more = self.what(s, &f.texts);
        // LibreOffice makes a shape with text that is not a box as small or as long as its text, and cuts it.
        // It takes the first `shapeType` that is said, and Word the last one: those that are almost a box
        // are one there. The others would no longer be told from it.
        let box_like = |p: &str| p.starts_with("round") || p.starts_with("snip") || matches!(p, "foldedCorner" | "flowChartProcess" | "flowChartAlternateProcess" | "bevel" | "plaque");
        let says = |b: &Block| !matches!(b, Block::P(p) if p.ins.is_empty());
        if matches!(&s.kind, Kind::Geom { prst, .. } if box_like(prst)) && s.id.and_then(|i| f.texts.iter().find(|t| t.0 == i)).is_some_and(|t| t.1.iter().any(says)) {
            more.insert_str(0, &property("shapeType", 202));
        }
        more += unseen(&f.kept.word);
        let x = self.placed(f.anchor.as_ref(), size, on_its_side(s.bbox.rot), &s.name, s.description.as_deref().unwrap_or(""), &more);
        let changed = self.changed();
        let _ = match &s.kind {
            Kind::Group(v) => {
                let from = (self.corner.0 - twips(s.bbox.x), self.corner.1 - twips(s.bbox.y));
                let inside: String = v.iter().map(|c| self.child(c, &f.texts, 1, from)).collect();
                write!(self.o, "{{{changed}{{\\shpgrp{{\\*\\shpinst{x}{inside}}}}}}}")
            }
            _ => {
                let t = self.text_of(s, &f.texts);
                write!(self.o, "{{{changed}{{\\shp{{\\*\\shpinst{x}{t}}}}}}}")
            }
        };
    }
    /// A shape of a group, in twips from the corner of what holds the group, which is at `from`.
    fn child(&mut self, s: &Shape, texts: &[(u32, Vec<Block>)], level: usize, from: (i64, i64)) -> String {
        if level > 15 {
            return String::new();
        }
        let b = &s.bbox;
        let (x, y, w, h) = if on_its_side(b.rot) { (b.x + (b.w - b.h) / 2, b.y + (b.h - b.w) / 2, b.h, b.w) } else { (b.x, b.y, b.w, b.h) };
        let mut o = String::new();
        for (k, v) in [("relLeft", x), ("relTop", y), ("relRight", x + w), ("relBottom", y + h)] {
            o += &property(k, twips(v));
        }
        for (k, v) in [("wzName", s.name.as_str()), ("wzDescription", s.description.as_deref().unwrap_or(""))] {
            if !v.is_empty() {
                o += &words(k, v);
            }
        }
        o += &self.what(s, texts);
        if let Kind::Group(v) = &s.kind {
            v.iter().for_each(|c| o += &self.child(c, texts, level + 1, from));
            // LibreOffice takes that of the group outside if a group does not say its place in the text.
            let [l, t, w, h] = [x, y, w, h].map(twips);
            let (l, t) = (l + from.0, t + from.1);
            return format!("{{\\shpgrp{{\\*\\shpinst\\shpleft{l}\\shptop{t}\\shpright{}\\shpbottom{}{o}}}}}", l + w, t + h);
        }
        let t = self.text_of(s, texts);
        format!("{{\\shp{{\\*\\shpinst{o}{t}}}}}")
    }
    fn text_of(&mut self, s: &Shape, texts: &[(u32, Vec<Block>)]) -> String {
        let Some((_, b)) = s.id.and_then(|i| texts.iter().find(|t| t.0 == i)) else { return String::new() };
        // Without its end LibreOffice forgets how the last paragraph is, and that of the paragraph outside.
        let t = self.story(|w| w.blocks(b, End::Par));
        format!("{{\\shptxt {t}}}")
    }

    /// The properties of what a shape is: geometry, fill, line and how its text goes.
    fn what(&mut self, s: &Shape, texts: &[(u32, Vec<Block>)]) -> String {
        let b = &s.bbox;
        let mut o = String::new();
        if b.rot.abs() > 0.01 {
            o += &property("rotation", fixed(b.rot.rem_euclid(360.)));
        }
        for (k, v) in [("fFlipH", b.fh), ("fFlipV", b.fv)] {
            if v {
                o += &property(k, 1);
            }
        }
        let (w, h) = (b.w.max(1) as f32 / 12_700., b.h.max(1) as f32 / 12_700.);
        let text = s.id.is_some_and(|i| texts.iter().any(|t| t.0 == i));
        let mut open = false;
        match &s.kind {
            Kind::Group(_) => {
                for (k, v) in [("groupLeft", b.x), ("groupTop", b.y), ("groupRight", b.x + b.w), ("groupBottom", b.y + b.h)] {
                    o += &property(k, twips(v));
                }
                return o;
            }
            Kind::Image { middle, clip } => {
                let Some(p) = self.pict(*middle, w, h, "") else { return o };
                o += &property("shapeType", 75);
                for (k, v) in ["cropFromLeft", "cropFromTop", "cropFromRight", "cropFromBottom"].iter().zip(clip) {
                    if v.abs() > 1e-4 {
                        o += &property(k, fixed(*v));
                    }
                }
                o += &raw("pib", &p);
            }
            Kind::Connector(p) => {
                open = true;
                o += &property("shapeType", match p.as_str() {
                    "bentConnector2" => 33,
                    "bentConnector3" => 34,
                    "bentConnector4" => 35,
                    "bentConnector5" => 36,
                    "curvedConnector2" => 37,
                    "curvedConnector3" => 38,
                    "curvedConnector4" => 39,
                    "curvedConnector5" => 40,
                    "straightConnector1" => 32,
                    _ => 20,
                });
            }
            Kind::Geom { prst, .. } if prst == "line" => {
                open = true;
                o += &property("shapeType", 20);
            }
            Kind::Geom { prst, aj } => {
                if s.text.as_ref().is_some_and(|t| t.warp.is_some()) {
                    self.warn("El texto curvado se guarda en RTF como texto corriente.");
                }
                let known = NUMBERS.iter().find(|n| n.0 == prst).map(|n| n.1);
                match (known, aj.first()) {
                    (Some(n), None) => o += &property("shapeType", if n == 1 && text { 202 } else { n as i64 }),
                    (Some(2), Some((_, v))) => o += &(property("shapeType", 2) + &property("adjustValue", v.clamp(&0, &50_000) * 21_600 / 100_000)),
                    _ => {
                        let find = |k: &str| aj.iter().find(|a| a.0 == k).map(|a| a.1 as f32);
                        match render::geometry::preset_curves(prst, &find, w, h) {
                            Some(p) => {
                                let paths: Vec<Path> = p.iter().filter(|p| p.fill || p.line).map(|p| curves(p, w as f64, h as f64)).collect();
                                open = !p.iter().any(|p| p.fill);
                                o += &free_form(&paths);
                            }
                            None => o += &property("shapeType", known.unwrap_or(1) as i64),
                        }
                    }
                }
            }
            Kind::Custom(p) => {
                open = !p.iter().any(|p| p.fill);
                o += &free_form(p);
            }
            Kind::Table(_) | Kind::Chart(_) | Kind::Formula(_) => {
                self.warn("Algún objeto de un grupo no se guarda en RTF.");
                return o + &property("shapeType", 1) + &property("fFilled", 0);
            }
        }
        o += &self.fill(s.fill.as_ref().filter(|_| !open));
        o += &line(s.line.as_ref());
        if let Some(t) = &s.text {
            let m = t.margins.unwrap_or([91_440, 45_720, 91_440, 45_720]);
            for (k, v) in ["dxTextLeft", "dyTextTop", "dxTextRight", "dyTextBottom"].iter().zip(m) {
                o += &property(k, v);
            }
            o += &property("anchorText", match t.anchor { Some(TextAnchor::Medium) => 1, Some(TextAnchor::Bottom) => 2, _ => 0 });
            if t.vertical || t.upwards {
                o += &property("txflTextFlow", if t.upwards { 2 } else { 3 });
            }
            if t.wrap == Some(false) {
                o += &property("WrapText", 2);
            }
        }
        o
    }

    fn fill(&mut self, f: Option<&Fill>) -> String {
        let solid = |c: &drawing::Color| {
            let mut o = property("fFilled", 1) + &property("fillColor", rgb(c));
            if c.alpha < 0.999 {
                o += &property("fillOpacity", fixed(c.alpha as f64));
            }
            o
        };
        match f {
            Some(Fill::Solid(c)) => solid(c),
            Some(Fill::Gradient(g)) if g.stops.len() > 1 => {
                let (a, b) = (&g.stops[0].1, &g.stops[g.stops.len() - 1].1);
                if g.stops.len() > 2 || g.radial {
                    self.warn("Algún degradado se simplifica en RTF.");
                }
                // The angle of OfficeArt goes the other way round and begins at the top.
                let angle = ((90. - g.angle as f64).rem_euclid(360.) + 180.).rem_euclid(360.) - 180.;
                let mut o = property("fFilled", 1) + &property("fillType", 7) + &property("fillColor", rgb(a)) + &property("fillBackColor", rgb(b));
                o += &property("fillAngle", fixed(angle));
                o += &property("fillFocus", 100);
                for (k, c) in [("fillOpacity", a), ("fillBackOpacity", b)] {
                    if c.alpha < 0.999 {
                        o += &property(k, fixed(c.alpha as f64));
                    }
                }
                o
            }
            Some(Fill::Gradient(g)) if !g.stops.is_empty() => solid(&g.stops[0].1),
            Some(Fill::Image { .. }) => {
                self.warn("Los rellenos con imágenes o tramas de las formas no se guardan en RTF.");
                property("fFilled", 0)
            }
            Some(Fill::Trama(h)) => {
                self.warn("Los rellenos con imágenes o tramas de las formas no se guardan en RTF.");
                solid(&h.background.unwrap_or(drawing::Color { alpha: 0.4, ..h.color }))
            }
            _ => property("fFilled", 0),
        }
    }
}

/// Turned so much that its width goes from top to bottom.
fn on_its_side(degrees: f64) -> bool {
    let d = degrees.rem_euclid(360.);
    (45. ..135.).contains(&d) || (225. ..315.).contains(&d)
}

fn line(l: Option<&drawing::Line>) -> String {
    let Some((l, c)) = l.and_then(|l| Some((l, l.color?))) else { return property("fLine", 0) };
    let mut o = property("fLine", 1) + &property("lineColor", rgb(&c)) + &property("lineWidth", l.width.clamp(0, 20_116_800));
    if c.alpha < 0.999 {
        o += &property("lineOpacity", fixed(c.alpha as f64));
    }
    let dash = match l.dash {
        DashStyle::Own(a, b) => return line(Some(&drawing::Line { dash: drawing::nearest_dash(0, a as f64 / 100., b as f64 / 100.), ..l.clone() })),
        DashStyle::Solid => 0,
        DashStyle::Point => 2,
        DashStyle::Dash => 6,
        DashStyle::LongDash => 7,
        DashStyle::DashDot => 8,
        DashStyle::ShortDash => 1,
        DashStyle::ShortDashDot => 3,
        DashStyle::ShortDashDotDot => 4,
        DashStyle::Dot => 5,
        DashStyle::LongDashDot => 9,
        DashStyle::LongDashDotDot => 10,
    };
    if dash > 0 {
        o += &property("lineDashing", dash);
    }
    for (k, e) in [("lineStartArrowhead", l.begin), ("lineEndArrowhead", l.end)] {
        if let Some(e) = e {
            o += &property(k, match e {
                ArrowHead::Triangle => 1,
                ArrowHead::Stealth => 2,
                ArrowHead::Diamond => 3,
                ArrowHead::Oval => 4,
                ArrowHead::Arrow => 5,
            });
        }
    }
    o
}

/// A drawn outline as the commands of a free form.
fn curves(p: &render::geometry::GeomPath, w: f64, h: f64) -> Path {
    let mut cmds = vec![];
    for (k, (v, closed)) in p.contours.iter().enumerate() {
        let at = |i: usize| (v[i].0 as f64, v[i].1 as f64);
        let mut i = 0;
        while i < v.len() {
            let (x, y) = at(i);
            if i == 0 {
                cmds.push(Cmd::M(x, y));
            } else if i + 2 < v.len() && p.curves.contains(&(k, i)) {
                let (b, c) = (at(i + 1), at(i + 2));
                cmds.push(Cmd::C([x, y, b.0, b.1, c.0, c.1]));
                i += 2;
            } else {
                cmds.push(Cmd::L(x, y));
            }
            i += 1;
        }
        if *closed {
            cmds.push(Cmd::Z);
        }
    }
    Path { w, h, cmds, fill: p.fill, line: p.line, shade: p.shade }
}

/// `pVertices` and `pSegmentInfo` of some paths, each one stretched to the whole box.
fn free_form(paths: &[Path]) -> String {
    const SIDE: f64 = 21_600.;
    let (mut points, mut segments): (Vec<String>, Vec<u16>) = (vec![], vec![]);
    for p in paths {
        let (sx, sy) = (SIDE / p.w.max(1e-6), SIDE / p.h.max(1e-6));
        let point = |x: f64, y: f64| format!("({},{})", (x * sx).round().clamp(-1e6, 1e6) as i64, (y * sy).round().clamp(-1e6, 1e6) as i64);
        let mut last = (0., 0.);
        for c in &p.cmds {
            if points.len() > MAX_POINTS {
                break;
            }
            match c {
                Cmd::M(x, y) => {
                    points.push(point(*x, *y));
                    segments.push(0x4000);
                    last = (*x, *y);
                }
                Cmd::L(x, y) => {
                    points.push(point(*x, *y));
                    segments.push(1);
                    last = (*x, *y);
                }
                Cmd::C(v) => {
                    points.extend([point(v[0], v[1]), point(v[2], v[3]), point(v[4], v[5])]);
                    segments.push(0x2001);
                    last = (v[4], v[5]);
                }
                Cmd::Q(v) => {
                    let to = |a: f64, b: f64| a + (b - a) * 2. / 3.;
                    points.extend([point(to(last.0, v[0]), to(last.1, v[1])), point(to(v[2], v[0]), to(v[3], v[1])), point(v[2], v[3])]);
                    segments.push(0x2001);
                    last = (v[2], v[3]);
                }
                Cmd::Z => segments.push(0x6001),
            }
        }
        segments.push(0x8000);
    }
    let info: Vec<String> = segments.iter().map(u16::to_string).collect();
    let mut o = property("shapeType", 0) + &property("geoLeft", 0) + &property("geoTop", 0) + &property("geoRight", 21_600) + &property("geoBottom", 21_600) + &property("shapePath", 4);
    o += &raw("pVertices", &format!("8;{};{}", points.len(), points.join(";")));
    o + &raw("pSegmentInfo", &format!("2;{};{}", info.len(), info.join(";")))
}
