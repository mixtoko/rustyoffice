//! Hands a presentation over to the accessibility check, and puts right what can be.
use super::*;
use crate::link::ClickAction;
use crate::{TextView, Way};
use render::Paint;
pub use ::accessibility::{Problem, MAX_ISSUES};
use ::accessibility::{Checker, Item};

/// Where a problem is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub slide: usize,
    pub shape: Option<u32>,
    /// Body and its two ends, if it is a part of a text.
    pub text: Option<(u32, BodyPos, BodyPos)>,
}
pub type Issue = ::accessibility::Issue<Place>;

/// More shapes than these on a slide are not compared to see in which order they are read.
const MAX_READ: usize = 300;

fn labels(f: &Elem) -> Option<&Elem> {
    f.elems().find(|e| e.local().starts_with("nv"))?.child("cNvPr")
}
/// It says of itself that there is nothing to tell.
pub(super) fn is_decorative(f: &Elem) -> bool {
    let mut yes = false;
    if let Some(c) = labels(f) {
        c.walk(&mut |e| yes |= e.is("decorative") && matches!(e.attr("val").as_deref(), Some("1" | "true")));
    }
    yes
}
fn alternative(f: &Elem) -> String {
    let c = labels(f);
    ["descr", "title"].iter().find_map(|k| c?.attr(k).filter(|s| !s.trim().is_empty())).unwrap_or_default()
}
fn table_in(f: &Elem) -> Option<&Elem> {
    f.child("graphic")?.child("graphicData")?.child("tbl")
}
/// A picture, chart or drawing that has to be told. A group, if something in it has nothing to say.
fn is_figure(f: &Elem, depth: usize) -> bool {
    match f.local() {
        "pic" => true,
        "graphicFrame" => table_in(f).is_none(),
        "grpSp" if depth < 20 => {
            let mut text = String::new();
            text_of(f, &mut text);
            text.trim().is_empty() || f.elems().any(|e| is_figure(e, depth + 1) && !is_decorative(e) && alternative(e).trim().is_empty())
        }
        _ => false,
    }
}
fn overlap(a: &[f32; 4], b: &[f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// What there is behind something: a colour, or who knows.
#[derive(Clone, Copy, PartialEq)]
enum Behind {
    Colour(u32),
    Unknown,
}
fn contains(points: &[(f32, f32)], (x, y): (f32, f32)) -> bool {
    let mut inside = false;
    for (k, a) in points.iter().enumerate() {
        let b = points[(k + 1) % points.len()];
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
    }
    inside
}
/// Points and commands gone through on each slide to see what is behind its texts, at most: from there on
/// nobody knows.
const MAX_LOOKS: usize = 200_000_000;
/// The colour that is seen behind a box, going through what was painted before it.
fn behind(commands: &[Command], c: [f32; 4], looks: &mut usize) -> Behind {
    let points = |o: &Command| match o {
        Command::Polygon { points, .. } => points.len(),
        Command::Figure(g) => g.contours.iter().map(|c| c.0.len()).sum(),
        _ => 0,
    };
    *looks = looks.saturating_add(commands.iter().map(|o| 1 + points(o)).sum());
    if *looks > MAX_LOOKS {
        return Behind::Unknown;
    }
    let mut now = Behind::Unknown;
    let covers = |r: [f32; 4]| r[0] <= c[0] + 0.5 && r[1] <= c[1] + 0.5 && r[0] + r[2] >= c[0] + c[2] - 0.5 && r[1] + r[3] >= c[1] + c[3] - 0.5;
    let corners = [(c[0], c[1]), (c[0] + c[2], c[1]), (c[0] + c[2], c[1] + c[3]), (c[0], c[1] + c[3])];
    let area = |points: &[(f32, f32)], paint: Option<u32>, now: Behind| {
        let (mut a, mut b) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for p in points {
            a = (a.0.min(p.0), a.1.min(p.1));
            b = (b.0.max(p.0), b.1.max(p.1));
        }
        if points.len() < 3 || !overlap(&[a.0, a.1, b.0 - a.0, b.1 - a.1], &c) {
            return now;
        }
        match paint {
            Some(p) if corners.iter().all(|q| contains(points, *q)) || covers([a.0, a.1, b.0 - a.0, b.1 - a.1]) && points.len() <= 5 => Behind::Colour(p),
            _ => Behind::Unknown,
        }
    };
    for o in commands {
        now = match o {
            Command::Rect { x, y, w, h, color } if overlap(&[*x, *y, *w, *h], &c) => {
                if covers([*x, *y, *w, *h]) {
                    Behind::Colour(*color)
                } else if *h < c[3] * 0.2 {
                    // An underline.
                    now
                } else {
                    Behind::Unknown
                }
            }
            Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } if overlap(&[*x, *y, *w, *h], &c) => Behind::Unknown,
            Command::Polygon { points, color } => area(points, Some(*color), now),
            Command::Figure(g) => match (&g.fill, &g.contours[..]) {
                (None, _) => now,
                (Some(Paint::Solid(p, alpha)), [(points, _)]) if *alpha >= 0.99 => area(points, Some(*p), now),
                (_, v) => v.iter().fold(now, |n, (points, _)| area(points, None, n)),
            },
            _ => now,
        };
    }
    now
}

/// One of the things of a slide that are read, in the order of the file.
struct Read {
    id: u32,
    bbox: [f32; 4],
    title: bool,
    text: String,
}
/// The first one that is read after another it should come before: which one, and that other.
fn out_of_order(v: &[Read]) -> Option<(usize, usize)> {
    for (j, b) in v.iter().enumerate() {
        for (k, a) in v[..j].iter().enumerate().filter(|a| !a.1.title) {
            let above = b.bbox[1] + b.bbox[3] <= a.bbox[1] && a.bbox[0] < b.bbox[0] + b.bbox[2] && b.bbox[0] < a.bbox[0] + a.bbox[2];
            if (b.title && !overlap(&a.bbox, &b.bbox)) || above {
                return Some((j, k));
            }
        }
    }
    None
}

impl Editor {
    fn things_read(&mut self, i: usize, views: &[ShapeView]) -> Vec<Read> {
        let title = self.outline_shapes(i).0;
        let Ok(x) = self.xml(i) else { return vec![] };
        let Some(t) = scoped(&x.0) else { return vec![] };
        let mut out = vec![];
        for v in views.iter().filter(|v| !v.line && v.rotation == 0.) {
            let Some(f) = t.elems().find(|e| e.id == v.id) else { continue };
            // The footer is said last wherever it is.
            if is_decorative(f) || placeholder_of(f).is_some_and(|m| matches!(m.0.as_str(), "ftr" | "sldNum" | "dt")) {
                continue;
            }
            let mut text = String::new();
            text_of(f, &mut text);
            if text.trim().is_empty() {
                text = alternative(f);
                if !is_figure(f, 0) {
                    continue;
                }
            }
            if text.trim().is_empty() {
                text = labels(f).and_then(|c| c.attr("name")).unwrap_or_default();
            }
            out.push(Read { id: v.id, bbox: v.bbox, title: Some(v.id) == title, text });
        }
        if out.len() > MAX_READ { vec![] } else { out }
    }
    /// Everything found, slide by slide. It draws them all: not for every key. A drawing has no
    /// titles and no order to be read in.
    pub fn check_accessibility(&mut self, f: &mut Fonts, title: &str, drawing: bool) -> Vec<Issue> {
        let mut c = Checker::default();
        c.document(title, Some("-"));
        for i in 0..self.num() {
            if c.is_full() {
                break;
            }
            let whole = Place { slide: i, shape: None, text: None };
            if !drawing {
                let said = self.title(i);
                c.add(Item::Slide { place: whole, title: &said });
            }
            let Ok((page, views)) = self.draw(i, f) else { continue };
            if !drawing {
                let v = self.things_read(i, &views);
                if let Some((b, a)) = out_of_order(&v) {
                    c.add(Item::Unordered { place: Place { shape: Some(v[b].id), ..whole }, text: &v[b].text, before: &v[a].text });
                }
            }
            let mut looks = 0;
            for v in &views {
                let Ok(x) = self.xml(i) else { break };
                let Some(f) = scoped(&x.0).and_then(|t| t.elems().find(|e| e.id == v.id)) else { continue };
                let place = Place { shape: Some(v.id), ..whole };
                if is_figure(f, 0) && !is_decorative(f) {
                    c.add(Item::Object { place, alt: &alternative(f) });
                }
                if let Some(t) = table_in(f) {
                    let rows = t.elems().filter(|e| e.is("tr")).count();
                    let mut merged = false;
                    t.walk(&mut |e| merged |= e.is("tc") && ["gridSpan", "rowSpan"].iter().any(|k| e.attr(k).and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n > 1)));
                    let header = t.child("tblPr").and_then(|p| p.attr("firstRow")).is_some_and(|v| matches!(v.as_str(), "1" | "true"));
                    let mut text = String::new();
                    text_of(f, &mut text);
                    c.add(Item::Table { place, rows, header, merged, text: &text });
                }
                let mut linked = false;
                f.walk(&mut |e| linked |= e.is("hlinkClick"));
                let own = page.commands.get(..v.commands.1).unwrap_or(&[]);
                for t in v.text.iter().chain(v.cells.iter().map(|c| &c.text)) {
                    if v.rotation == 0. && t.frame.way == Way::Level {
                        self.contrast(&mut c, place, t, own, &mut looks);
                    }
                    if linked {
                        self.links_in(&mut c, place, t);
                    }
                }
            }
        }
        c.finish()
    }
    fn contrast(&self, c: &mut Checker<Place>, place: Place, t: &TextView, commands: &[Command], looks: &mut usize) {
        // Consecutive pieces that look the same are one thing.
        let mut last: Option<((usize, u32, u32, u32, bool), usize, usize, String)> = None;
        let put = |c: &mut Checker<Place>, x: Option<((usize, u32, u32, u32, bool), usize, usize, String)>| {
            if let Some(((p, color, background, size, bold), a, b, text)) = x {
                let place = Place { text: Some((t.body, BodyPos { p, i: a }, BodyPos { p, i: b })), ..place };
                c.add(Item::Text { place, text: &text, color, background, size: f32::from_bits(size), bold });
            }
        };
        for k in t.checkpoints.iter().filter(|k| !k.log.trim().is_empty()) {
            let w = k.shape.width * k.size;
            // The letters, without the room above and below them.
            let bbox = [k.x, k.y + k.h * 0.2, w, k.h * 0.6];
            let ground = k.letter.fill.map_or_else(|| behind(commands, bbox, looks), Behind::Colour);
            let Behind::Colour(ground) = ground else { continue };
            let seen = if k.letter.opacity < 100 { ooxml::theme::mix(ground, k.letter.color, k.letter.opacity as f64 / 100.) } else { k.letter.color };
            let look = (k.para, seen, ground, k.size.to_bits(), k.letter.bold);
            match &mut last {
                Some(x) if x.0 == look => {
                    x.2 = k.end;
                    x.3.push(' ');
                    x.3.push_str(k.said());
                }
                _ => put(c, last.replace((look, k.begin, k.end, k.said().to_string()))),
            }
        }
        put(c, last);
    }
    fn links_in(&mut self, c: &mut Checker<Place>, place: Place, t: &TextView) {
        let mut seen: Option<(BodyPos, BodyPos)> = None;
        for k in &t.checkpoints {
            let at = BodyPos { p: k.para, i: k.end };
            if k.end == k.begin || seen.is_some_and(|s| s.0.p == at.p && at.i <= s.1.i) {
                continue;
            }
            let Some((ClickAction::Web(target), a, b)) = self.link_range(place.slide, t.body, at) else { continue };
            seen = Some((a, b));
            let text: String = t.checkpoints.iter().filter(|q| q.para == a.p && q.begin >= a.i && q.end <= b.i).map(|q| q.said()).collect();
            c.add(Item::Link { place: Place { text: Some((t.body, a, b)), ..place }, text: &text, target: &target });
        }
    }
    /// Puts right, in one step, those that need no answer.
    pub fn fix_accessibility(&mut self, f: &mut Fonts, v: &[Issue]) -> R<()> {
        self.group(|e| {
            let (mut done, mut why) = (false, String::from("este aviso no se arregla solo"));
            for i in v {
                let Some(p) = i.place else { continue };
                match (i.problem, p.shape, p.text) {
                    (Problem::NoHeaderRow, Some(id), _) => {
                        let Some(mut l) = e.table_look(p.slide, id) else { continue };
                        l.flags[0] = true;
                        e.set_table_look(p.slide, id, &l, false)?;
                    }
                    (Problem::LowContrast { better, .. }, Some(id), Some((body, a, b))) => {
                        e.format_value(p.slide, id, body, a, b, &TextFormat::Color(Some(better)))?;
                    }
                    (Problem::ReadingOrder, ..) => {
                        if let Err(s) = e.order_as_seen(p.slide, f) {
                            why = s;
                            continue;
                        }
                    }
                    _ => continue,
                }
                done = true;
            }
            if done { Ok(()) } else { Err(why) }
        })
    }
    /// Leaves what is on a slide to be read from the title and from top to bottom, without
    /// anything being covered by something else that did not cover it.
    fn order_as_seen(&mut self, i: usize, f: &mut Fonts) -> R<()> {
        let (_, views) = self.draw(i, f)?;
        let mut read = self.things_read(i, &views);
        let mut order: Vec<(u32, [f32; 4])> = views.iter().map(|v| (v.id, v.bbox)).collect();
        for _ in 0..4 * MAX_READ {
            let Some((b, a)) = out_of_order(&read) else {
                return self.stack(i, &order.iter().map(|o| o.0).collect::<Vec<_>>());
            };
            let at = |id: u32| order.iter().position(|o| o.0 == id).ok_or("la forma ya no está");
            let (kb, ka) = (at(read[b].id)?, at(read[a].id)?);
            // One goes down to just under the other or, if that would cover it, the other goes up.
            if !order[ka..kb].iter().any(|o| overlap(&o.1, &order[kb].1)) {
                let x = order.remove(kb);
                order.insert(ka, x);
                let x = read.remove(b);
                read.insert(a, x);
            } else if !order[ka + 1..=kb].iter().any(|o| overlap(&o.1, &order[ka].1)) {
                let x = order.remove(ka);
                order.insert(kb, x);
                let x = read.remove(a);
                read.insert(b, x);
            } else {
                break;
            }
        }
        Err("al cambiar el orden, unas formas taparían a otras: hazlo con Organizar".into())
    }
    /// It changes with whatever changes in the slides or in their order.
    pub fn edition(&self) -> u64 {
        self.versions().iter().fold(0, |a: u64, v| a.wrapping_mul(1_000_003).wrapping_add(*v))
    }
    /// The same address, with other words.
    pub fn set_link_text(&mut self, i: usize, id: u32, body: u32, from: BodyPos, until: BodyPos, text: &str) -> R<()> {
        let text: String = text.trim().chars().filter(|c| !c.is_control()).take(1000).collect();
        if text.is_empty() {
            return Err("escribe el texto del enlace".into());
        }
        let (target, ..) = self.link_range(i, body, until).ok_or("aquí no hay ningún enlace")?;
        self.group(|e| {
            let (body, end) = e.write(i, id, body, from, until, &text, &[])?;
            if e.link_range(i, body, end).is_none() {
                e.link(i, id, body, from, end, Some(&target))?;
            }
            Ok(())
        })
    }
    /// Writes the title of a slide; if it has no place for it, one is made at the top.
    pub fn set_slide_title(&mut self, i: usize, text: &str) -> R<()> {
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(500).collect();
        if text.is_empty() {
            return Err("escribe el título".into());
        }
        self.group(|e| {
            if e.outline_shapes(i).0.is_none() {
                let (w, h) = e.size_of(i);
                let xf = xfrm_xml([w * 0.05, h * 0.03, w * 0.9, h * 0.13]);
                let lang = crate::text_language();
                let id = e.put(i, |p, a, _, n| {
                    let name = ooxml::word("Título");
                    format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{p}:cNvSpPr><{a}:spLocks noGrp=\"1\"/></{p}:cNvSpPr><{p}:nvPr><{p}:ph type=\"title\"/></{p}:nvPr></{p}:nvSpPr><{p}:spPr>{}</{p}:spPr><{p}:txBody><{a}:bodyPr><{a}:normAutofit/></{a}:bodyPr><{a}:lstStyle/><{a}:p><{a}:endParaRPr lang=\"{lang}\"/></{a}:p></{p}:txBody></{p}:sp>", xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:")))
                })?;
                // Read before the rest.
                e.z_order(i, &[id], false)?;
            }
            let o = OutlineSlide { title: Some(text.clone()), ..e.outline(i) };
            e.set_outline(i, &o, false)
        })
    }
}
/// It can be put right without asking anything.
pub fn has_fix(p: Problem) -> bool {
    matches!(p, Problem::NoHeaderRow | Problem::LowContrast { .. } | Problem::ReadingOrder)
}

#[cfg(test)]
#[path = "accessibility_tests.rs"]
mod tests;
