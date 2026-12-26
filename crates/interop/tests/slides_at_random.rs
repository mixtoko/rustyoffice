//! Presentations and drawings changed at random, as somebody does for a while: undoing everything has
//! to give the document there was and redoing it the one there is, nothing may lead to what is not
//! there, and once saved and opened, in our format and in ODF, it has to be the same document.
//!
//! `SLIDES_SEEDS=0..500` tries others, and `SLIDES_ONE=17` tells what is done in one.
#[path = "random/deck.rs"]
mod deck;

use deck::{made, Desk};
use presentation::animation::Start;
use presentation::edit::Editor;
use presentation::ShapeView;
use render::{Canvas, Command, Fonts, Painter};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// What is wrong: a word that says which kind of thing, and the details.
type Fault = (String, String);

fn parts(b: &[u8]) -> BTreeMap<String, Vec<u8>> {
    testdir::package::parts(b).unwrap().into_iter().collect()
}
fn short(s: &str, at: usize) -> String {
    let from = (0..=at.saturating_sub(120).min(s.len())).rev().find(|i| s.is_char_boundary(*i)).unwrap_or(0);
    s[from..].chars().take(320).collect()
}
/// The first thing that is not the same in two files.
fn other_parts(a: &[u8], b: &[u8]) -> Option<String> {
    let (a, b) = (parts(a), parts(b));
    let names = |x: &BTreeMap<String, Vec<u8>>, y: &BTreeMap<String, Vec<u8>>| x.keys().filter(|k| !y.contains_key(*k)).cloned().collect::<Vec<_>>();
    let (gone, new) = (names(&a, &b), names(&b, &a));
    if !gone.is_empty() || !new.is_empty() {
        return Some(format!("not there: {gone:?}; new: {new:?}"));
    }
    let (n, x) = a.iter().find(|(n, x)| b[*n] != **x)?;
    let (x, y) = (String::from_utf8_lossy(x), String::from_utf8_lossy(&b[n]));
    let at = x.bytes().zip(y.bytes()).take_while(|(a, b)| a == b).count();
    Some(format!("{n}\n    was {}\n    is  {}", short(&x, at), short(&y, at)))
}
/// Parts that nothing leads to.
fn left_over(b: &[u8]) -> Vec<String> {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    let rels: Vec<String> = q.names().filter(|n| n.ends_with(".rels")).map(String::from).collect();
    let mut linked: Vec<String> = vec!["[content_types].xml".into()];
    for r in rels {
        let owner = r.replacen("_rels/", "", 1).trim_end_matches(".rels").to_string();
        linked.extend(q.relationships(&owner).into_values().map(|x| x.target.to_lowercase()));
        linked.push(r);
    }
    q.names().filter(|n| !linked.iter().any(|x| x == n)).map(String::from).collect()
}

fn plain(c: &Command) -> String {
    match c {
        Command::Text { x, y, size, color, shape, rotation } => format!("Text {:?} {x:.2} {y:.2} {size:.2} {color:06x} {rotation:.2} {:?}", shape.text, shape.width),
        Command::Image { x, y, w, h, data, clip } => format!("Image {x:.2} {y:.2} {w:.2} {h:.2} {} {clip:?}", data.len()),
        // A shadow is painted in whole points: a hair of difference in its place may give one more.
        Command::Figure(d) if matches!(d.fill, Some(render::Paint::Image { .. })) => format!("Figure of a picture {:.0?}", d.contours.first().and_then(|c| c.0.first())),
        c => format!("{c:?}"),
    }
}
/// All that is seen and said of each slide, a line for each thing.
fn all(e: &mut Editor, f: &mut Fonts) -> Vec<Vec<String>> {
    (0..e.num())
        .map(|i| {
            let (p, v) = e.draw(i, f).unwrap();
            let mut o = vec![format!("page {} {}", p.width, p.height)];
            o.extend(p.commands.iter().map(plain));
            let at = |id: u32| v.iter().position(|s| s.id == id);
            o.extend(v.iter().map(|s| format!("shape {:?} {:.1} {:?} line {} group {} {:?} lock {:?} within {:?}", s.bbox.map(|x| (x * 10.).round() / 10.), s.rotation, s.placeholder, s.line, s.group, s.flip, s.lock, s.within)));
            o.extend(e.animation_list(i).iter().map(|x| format!("effect {:?} {:?} {:?} {:?} {} {} {} {:?} {:?} {:?} {:?} {:?}", x.shape.map(at), x.name, x.effect, x.start, x.output, x.delay_ms, x.dur_ms, x.para, x.trigger.map(at), x.build_level, x.options, x.sound.as_ref().map(|s| &s.1))));
            o.extend(e.triggers(i).iter().map(|x| format!("trigger {:?} {}", at(x.0), x.1.len())));
            o.extend(v.iter().filter_map(|s| Some(format!("action {:?} {:?}", at(s.id), e.click_action(i, s.id)?))));
            o.extend(v.iter().filter(|s| s.line).map(|s| format!("joins {:?} {:?}", at(s.id), e.joins(i, s.id).map(|u| u.map(|u| (at(u.shape), u.position))))));
            o.push(format!("notes {:?}", e.notes(i)));
            o.push(format!("hidden {} transition {:?} advance {:?} sound {:?}", e.hidden(i), e.transition(i), e.advance(i), e.transition_sound(i).map(|s| s.1)));
            o.push(format!("section {:?}", e.section_name(i)));
            o.extend(e.comments(i).iter().map(|c| format!("comment {} {:?} {:?}", c.author, c.text, c.at)));
            o
        })
        .collect()
}
/// The first line that is not the same.
fn first_other(a: &[Vec<String>], b: &[Vec<String>]) -> Option<(String, String)> {
    if a.len() != b.len() {
        return Some(("slides".into(), format!("{} slides and {}", a.len(), b.len())));
    }
    a.iter().zip(b).enumerate().find_map(|(i, (x, y))| {
        let k = x.iter().zip(y).position(|(a, b)| a != b).or((x.len() != y.len()).then_some(x.len().min(y.len())))?;
        let (p, q) = (x.get(k).map_or("nothing", |s| s), y.get(k).map_or("nothing", |s| s));
        let at = p.bytes().zip(q.bytes()).take_while(|(a, b)| a == b).count();
        Some((p.split(' ').next().unwrap_or("").to_string(), format!("slide {i}, line {k}\n    {}\n    {}", short(p, at), short(q, at))))
    })
}

const ZONE: usize = 12;
fn pixels(e: &mut Editor, i: usize, f: &mut Fonts, scale: f32) -> (usize, usize, Vec<u32>) {
    let p = e.page(i, f).unwrap();
    let side = |s: f32| ((s * scale) as usize).clamp(ZONE, 2000);
    let (w, h) = (side(p.width), side(p.height));
    let mut px = vec![0xFFFFFFFFu32; w * h];
    Painter::default().paint(&mut Canvas::new(&mut px, w, h), &p.commands, scale, 0., 0.);
    (w, h, px)
}
/// The mean colour of each zone of a slide.
fn zones(e: &mut Editor, i: usize, f: &mut Fonts) -> (usize, Vec<[i32; 3]>) {
    let (w, h, px) = pixels(e, i, f, 0.5);
    let (cols, rows) = (w / ZONE, h / ZONE);
    let mean = |c: usize, r: usize| {
        let mut s = [0i32; 3];
        for y in 0..ZONE {
            for x in 0..ZONE {
                let v = px[(r * ZONE + y) * w + c * ZONE + x];
                (0..3).for_each(|k| s[k] += (v >> (16 - 8 * k) & 255) as i32);
            }
        }
        s.map(|x| x / (ZONE * ZONE) as i32)
    };
    (cols, (0..rows).flat_map(|r| (0..cols).map(move |c| (c, r))).map(|(c, r)| mean(c, r)).collect())
}
fn seen_other(a: &(usize, Vec<[i32; 3]>), b: &(usize, Vec<[i32; 3]>)) -> Option<String> {
    if (a.0, a.1.len()) != (b.0, b.1.len()) {
        return Some(format!("of another size: {} x {}, {} x {}", a.0, a.1.len() / a.0, b.0, b.1.len() / b.0));
    }
    let far = |k: &usize| (0..3).any(|c| (a.1[*k][c] - b.1[*k][c]).abs() > 48);
    let v: Vec<usize> = (0..a.1.len()).filter(far).collect();
    let at = |k: &usize| ((k % a.0) * ZONE * 2, (k / a.0) * ZONE * 2);
    (v.len() > 2).then(|| format!("{} zones of {}: at {:?}", v.len(), a.1.len(), v.iter().take(8).map(at).collect::<Vec<_>>()))
}
/// What is known to be seen otherwise in ODF: a fontwork that loses its box or its colours, which is said, the
/// focus of a rectangular gradient out of the middle, and the picture that fills a flipped shape.
fn known_other(slide: &str, warnings: &[String]) -> bool {
    let flipped = |s: &str| s.contains(" flipH=\"1\"") || s.contains(" flipV=\"1\"");
    warnings.iter().any(|w| w.contains("grupo girado")) && slide.contains("<p:graphicFrame>")
        || warnings.iter().any(|w| w.contains("Fontwork")) && slide.contains("<a:prstTxWarp")
        || slide.contains("<a:path path=\"rect\"><a:fillToRect l=\"25000\"")
        || slide.split("<p:sp>").any(|s| flipped(s) && s.split("</p:spPr>").next().is_some_and(|s| s.contains("<a:blipFill")))
        // Flipped by its group.
        || slide.split("<p:grpSpPr>").skip(1).any(|g| flipped(g.split("</p:grpSpPr>").next().unwrap_or_default())) && slide.contains("<a:blipFill")
}
/// Whether the text of a placeholder does not fit in it: LibreOffice makes it smaller, whatever the file
/// says, and so are those of ODP.
fn tight(e: &mut Editor, i: usize, f: &mut Fonts) -> bool {
    let (p, v) = e.draw(i, f).unwrap();
    v.iter().filter(|s| s.placeholder.is_some()).any(|s| {
        let title = s.placeholder.as_ref().is_some_and(|p| matches!(p.as_str(), "title" | "ctrTitle"));
        let letters: Vec<(f32, f32)> = p.commands[s.commands.0..s.commands.1].iter().filter_map(|c| if let Command::Text { y, size, .. } = c { Some((*y, *size)) } else { None }).collect();
        let mut rows: Vec<i32> = letters.iter().map(|l| l.0 as i32).collect();
        rows.dedup();
        let said: usize = s.text.iter().flat_map(|t| e.lines_of(i, t.body)).flatten().map(|l| 1 + l.matches(['\n', '\u{b}']).count()).sum();
        let size = letters.iter().fold(0f32, |a, l| a.max(l.1));
        // Those that say how small they are drawn go with it.
        rows.last().is_some_and(|y| *y as f32 > s.bbox[1] + s.bbox[3] - 3.6) || title && (rows.len() + said).saturating_sub(1) as f32 * size * 1.2 > s.bbox[3] - 7.2
    })
}
/// What must go on being so in the other format, slide by slide: a word for each kind of thing.
fn kept(e: &mut Editor, f: &mut Fonts, drawing: bool) -> Vec<Vec<(&'static str, String)>> {
    (0..e.num())
        .map(|i| {
            // In ODF those are of the master: they are behind, whatever their place was.
            let foot = |s: &ShapeView| s.placeholder.as_ref().is_some_and(|p| matches!(p.as_str(), "dt" | "ftr" | "sldNum"));
            let (feet, v): (Vec<ShapeView>, Vec<ShapeView>) = e.draw_every(i, f).unwrap().1.into_iter().partition(foot);
            let mut o = vec![];
            let mut said: Vec<String> = feet.iter().map(|s| format!("{:?} {:?}", s.placeholder, s.text.as_ref().and_then(|t| e.lines_of(i, t.body)))).collect();
            said.sort();
            o.push(("footers", said.join(" ")));
            let mut words: Vec<String> = vec![];
            for s in &v {
                let bodies: Vec<u32> = s.text.iter().map(|t| t.body).chain(s.cells.iter().map(|c| c.text.body)).filter(|b| *b != 0).collect();
                for b in bodies {
                    words.extend(e.lines_of(i, b).unwrap_or_default().into_iter().filter(|l| !l.trim().is_empty()));
                }
            }
            o.push(("text", words.join("|")));
            let top: Vec<ShapeView> = e.draw(i, f).unwrap().1.into_iter().filter(|s| !foot(s)).collect();
            let at = |id: u32| top.iter().position(|s| s.id == id);
            o.push(("shapes", format!("{:?}", top.iter().map(|s| (s.group, s.cells.len())).collect::<Vec<_>>())));
            let joins: Vec<_> = top.iter().filter(|s| s.line && s.measure.is_none()).map(|s| e.joins(i, s.id).map(|u| u.and_then(|u| at(u.shape)))).collect();
            o.push(("joins", format!("{joins:?}")));
            let actions: Vec<_> = top.iter().filter_map(|s| Some((at(s.id), e.click_action(i, s.id)?))).collect();
            o.push(("actions", format!("{actions:?}")));
            o.push(("comments", format!("{:?}", e.comments(i).iter().map(|c| (c.author.clone(), c.text.clone())).collect::<Vec<_>>())));
            if !drawing {
                let mut list = e.animation_list(i);
                let mut begun = vec![];
                for x in &mut list {
                    // Whatever it says, the first of those that a click starts begins with the click.
                    if let Some(t) = x.trigger.filter(|t| !begun.contains(t)) {
                        begun.push(t);
                        x.start = Start::Click;
                    }
                    // A tenth of an effect that takes no time is no time.
                    if x.dur_ms <= 1 {
                        x.options.gap = 0;
                    }
                }
                let anim: Vec<_> = list.iter().map(|x| format!("{:?} {:?} {:?} out {} {} {} {:?} {:?} {:?} {:?}", x.shape.map(at), x.effect, x.start, x.output, x.delay_ms, x.dur_ms, x.para, x.trigger.map(at), x.options, x.sound.as_ref().map(|s| &s.1))).collect();
                o.push(("effects", anim.join("; ")));
                o.push(("triggers", format!("{:?}", e.triggers(i).iter().map(|x| (at(x.0), x.1.iter().map(Vec::len).collect::<Vec<_>>())).collect::<Vec<_>>())));
                o.push(("notes", e.notes(i)));
                o.push(("hidden", e.hidden(i).to_string()));
                // The name of a sound is that of its file, where not every sign can be.
                let clean = |s: String| s.replace([' ', '&', 'á'], "_").replace("golpe___m_s", "golpe___mas");
                o.push(("transition", format!("{:?} {:?} {:?}", e.transition(i), e.advance(i), e.transition_sound(i).map(|s| clean(s.1)))));
                o.push(("section", format!("{:?}", e.section_name(i))));
                o.push(("placeholders", format!("{:?}", top.iter().filter_map(|s| s.placeholder.as_ref().map(|p| p.replace("obj", "body").replace("ctrTitle", "title"))).collect::<Vec<_>>())));
            }
            o
        })
        .collect()
}

/// What is tried in one document, and what of it is left out.
struct Try {
    seed: u64,
    drawing: bool,
    pieces: Vec<bool>,
    steps: Vec<bool>,
    /// The last ones saved: in our format and in ODF.
    files: [Vec<u8>; 2],
}
const PIECES: usize = 40;
impl Try {
    fn new(seed: u64) -> Try {
        let n = 5 + deck::Dice::new(seed, 3).roll(36);
        Try { seed, drawing: seed % 4 == 3, pieces: vec![true; PIECES], steps: vec![true; n], files: Default::default() }
    }
    fn run(&mut self, said: &mut Vec<String>) -> Vec<Fault> {
        let mut v = vec![];
        let r = catch_unwind(AssertUnwindSafe(|| self.go(said, &mut v)));
        if let Err(p) = r {
            let s = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            v.push(("panic".into(), s));
        }
        v
    }
    fn go(&mut self, said: &mut Vec<String>, v: &mut Vec<Fault>) {
        let skip = |k: usize| !self.pieces.get(k).copied().unwrap_or(true);
        let mut nothing = vec![];
        let first = made(self.seed, self.drawing, &skip, said).bytes().unwrap();
        let other = made(self.seed + 100_000, self.drawing, &|_| false, &mut nothing).bytes().unwrap();
        let mut w = Desk::new(Editor::new(first).unwrap(), Editor::new(other).unwrap(), self.drawing);
        // As it is written again without a change, and as it is seen.
        let before = w.e.bytes().unwrap();
        let seen_before = all(&mut w.e, &mut w.f);
        for k in 0..self.steps.len() {
            if self.steps[k] {
                w.step(self.seed, k as u64);
                said.append(&mut w.said);
            }
        }
        // If it was left with something undone, that goes too.
        while w.e.undo(true) {}
        let mut say = |k: &str, s: String| v.push((k.into(), s));
        let after = match w.e.bytes() {
            Ok(b) => b,
            Err(x) => return say("save", x),
        };
        let seen_after = all(&mut w.e, &mut w.f);
        for p in interop::strict::problems(&after) {
            say("strict", p);
        }
        let left = left_over(&after);
        if !left.is_empty() {
            say("left over", format!("{left:?}"));
        }
        // Undone and done again.
        while w.e.undo(false) {}
        if let Some((k, x)) = first_other(&seen_before, &all(&mut w.e, &mut w.f)) {
            say(&format!("undo seen {k}"), x);
        }
        match w.e.bytes() {
            Ok(b) => {
                if let Some(x) = other_parts(&before, &b) {
                    say("undo", x);
                }
            }
            Err(x) => say("save undone", x),
        }
        while w.e.undo(true) {}
        if let Some((k, x)) = first_other(&seen_after, &all(&mut w.e, &mut w.f)) {
            say(&format!("redo seen {k}"), x);
        }
        match w.e.bytes() {
            Ok(b) => {
                if let Some(x) = other_parts(&after, &b) {
                    say("redo", x);
                }
            }
            Err(x) => say("save redone", x),
        }
        // Opened again.
        let mut again = match Editor::new(after.clone()) {
            Ok(e) => e,
            Err(x) => return say("open", x),
        };
        if let Some((k, x)) = first_other(&seen_after, &all(&mut again, &mut w.f)) {
            say(&format!("opened {k}"), x);
        }
        // In the other format.
        let odf = if self.drawing { odf::slides::from_pptx_drawing(&after) } else { odf::slides::from_pptx(&after) };
        let odf = match odf {
            Ok(o) => o,
            Err(x) => return say("to odf", x),
        };
        for p in interop::strict::problems(&odf.bytes) {
            say("strict odf", p);
        }
        let back = match odf::slides::to_pptx(&odf.bytes) {
            Ok(o) => o.bytes,
            Err(x) => return say("from odf", x),
        };
        for p in interop::strict::problems(&back) {
            say("strict back", p);
        }
        let mut b = match Editor::new(back) {
            Ok(e) => e,
            Err(x) => return say("open back", x),
        };
        if b.num() != again.num() {
            return say("odf slides", format!("{} and {}", again.num(), b.num()));
        }
        let (x, y) = (kept(&mut again, &mut w.f, self.drawing), kept(&mut b, &mut w.f, self.drawing));
        // Their parts, in order.
        let mut q = ooxml::Package::from_bytes(after.clone()).unwrap();
        let pres = q.primary().unwrap();
        let rels = q.relationships(&pres);
        let slides: Vec<String> = q.xml(&pres).unwrap().child("sldIdLst").into_iter().flat_map(|l| l.all_items("sldId")).filter_map(|s| Some(rels.get(s.rel("id")?)?.target.clone())).collect();
        for i in 0..x.len() {
            for (p, q) in x[i].iter().zip(&y[i]) {
                if p.1 != q.1 {
                    // In a list, the first that is not the same.
                    let (a, b): (Vec<&str>, Vec<&str>) = (p.1.split("; ").collect(), q.1.split("; ").collect());
                    let k = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
                    let (a, b) = (a.get(k).unwrap_or(&"nothing"), b.get(k).unwrap_or(&"nothing"));
                    let at = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
                    say(&format!("odf {}", p.0), format!("slide {i}, {k}\n    {}\n    {}\n    {:?}", short(a, at), short(b, at), odf.warnings));
                }
            }
            let part = slides.get(i).map(|n| String::from_utf8(q.part(n).unwrap()).unwrap()).unwrap_or_default();
            if known_other(&part, &odf.warnings) || tight(&mut again, i, &mut w.f) {
                continue;
            }
            if let Some(x) = seen_other(&zones(&mut again, i, &mut w.f), &zones(&mut b, i, &mut w.f)) {
                if let Ok(p) = std::env::var("SLIDES_KEEP") {
                    for (k, e) in [("a", &mut again), ("b", &mut b)] {
                        let (w, h, px) = pixels(e, i, &mut w.f, 1.);
                        let mut o = format!("P6 {w} {h} 255\n").into_bytes();
                        px.iter().for_each(|p| o.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                        std::fs::write(format!("{p}/{}-{i}-{k}.ppm", self.seed), o).unwrap();
                    }
                }
                say("odf seen", format!("slide {i}: {x}"));
            }
        }
        if let Ok(p) = std::env::var("SLIDES_KEEP") {
            let ext = if self.drawing { "odg" } else { "odp" };
            std::fs::write(format!("{p}/{}.pptx", self.seed), &after).unwrap();
            std::fs::write(format!("{p}/{}.{ext}", self.seed), &odf.bytes).unwrap();
        }
        self.files = [after, odf.bytes];
    }
    /// Leaves out what is not needed to see the same kind of fault.
    fn smaller(&mut self, kind: &str) {
        for size in [8, 4, 2, 1, 1] {
            for which in 0..2 {
                let n = if which == 0 { self.steps.len() } else { self.pieces.len() };
                for from in (0..n).step_by(size).rev() {
                    let v = if which == 0 { &mut self.steps } else { &mut self.pieces };
                    let was = v.clone();
                    v[from..(from + size).min(n)].fill(false);
                    if *v == was {
                        continue;
                    }
                    if !self.run(&mut vec![]).iter().any(|f| f.0 == kind) {
                        *(if which == 0 { &mut self.steps } else { &mut self.pieces }) = was;
                    }
                }
            }
        }
    }
}

fn minute() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 60)
}

/// The slides tell the time: with another minute in the middle it is done again.
fn in_a_minute(seed: u64, said: &mut Vec<String>) -> (Try, Vec<Fault>) {
    loop {
        said.clear();
        let now = minute();
        let mut t = Try::new(seed);
        let v = t.run(said);
        if minute() == now {
            return (t, v);
        }
    }
}

#[test]
fn slides_changed_at_random() {
    let one = std::env::var("SLIDES_ONE").ok().and_then(|s| s.parse::<u64>().ok());
    let seeds = std::env::var("SLIDES_SEEDS").ok().and_then(|s| s.split_once("..").and_then(|(a, b)| Some(a.parse().ok()?..b.parse().ok()?))).unwrap_or(0..80u64);
    let seeds: Vec<u64> = one.map_or_else(|| seeds.collect(), |k| vec![k]);
    let only = std::env::var("SLIDES_KIND").ok();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(BTreeMap::<String, Vec<(u64, String)>>::new());
    std::panic::set_hook(Box::new(|p| eprintln!("panic at {}", p.location().map(|l| l.to_string()).unwrap_or_default())));
    let threads = std::env::var("SLIDES_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(seed) = seeds.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let mut said = vec![];
                    let v = in_a_minute(*seed, &mut said).1;
                    if one.is_some() {
                        eprintln!("{}", said.join("\n"));
                    }
                    for (k, x) in v {
                        found.lock().unwrap().entry(k).or_default().push((*seed, x));
                    }
                }
            });
        }
    });
    let _ = std::panic::take_hook();
    let found = found.into_inner().unwrap();
    if found.is_empty() {
        return;
    }
    let mut o = String::new();
    for (k, v) in found.iter().filter(|(k, _)| only.as_ref().is_none_or(|o| o == *k)) {
        let mut of: Vec<u64> = v.iter().map(|x| x.0).collect();
        of.dedup();
        o += &format!("\n== {k}: {} in {of:?}\n", v.len());
        // The one with less in it says more.
        let mut t = Try::new(v[0].0);
        t.smaller(k);
        let mut said = vec![];
        let f = t.run(&mut said);
        o += &format!("{}\n", said.join("\n"));
        for x in f.iter().filter(|f| f.0 == *k).take(3) {
            o += &format!("  {}\n", x.1);
        }
    }
    panic!("{o}");
}

/// LibreOffice opens what was left in both formats, and says the same in the same pages.
#[test]
#[ignore = "with LibreOffice"]
fn libreoffice_opens_what_is_left() {
    use std::process::{Command, Stdio};
    let dir = testdir::TempDir::new("slides-lo");
    let d = dir.path();
    // With the same name in the two, that some fields say.
    let mut seeds = vec![];
    for k in ["pptx", "odf"] {
        std::fs::create_dir(d.join(k)).unwrap();
    }
    for seed in 0..std::env::var("SLIDES_LO").ok().and_then(|s| s.parse().ok()).unwrap_or(16) {
        let (t, v) = in_a_minute(seed, &mut vec![]);
        assert!(v.is_empty(), "{seed}: {v:?}");
        // With every slide hidden there is nothing for LibreOffice to print.
        let mut e = Editor::new(t.files[0].clone()).unwrap();
        if (0..e.num()).all(|i| e.hidden(i)) {
            continue;
        }
        std::fs::write(d.join(format!("pptx/{seed}.pptx")), &t.files[0]).unwrap();
        std::fs::write(d.join(format!("odf/{seed}.{}", if t.drawing { "odg" } else { "odp" })), &t.files[1]).unwrap();
        seeds.push((seed, t.drawing));
    }
    // Before too, to have those that it does not open.
    if let Ok(p) = std::env::var("SLIDES_KEEP") {
        for (k, f) in ["pptx", "odf"].iter().flat_map(|k| std::fs::read_dir(d.join(k)).unwrap().map(move |f| (k, f.unwrap().path()))) {
            std::fs::copy(&f, format!("{p}/{k}-{}", f.file_name().unwrap().to_string_lossy())).unwrap();
        }
    }
    for k in ["pptx", "odf"] {
        let mut files: Vec<_> = std::fs::read_dir(d.join(k)).unwrap().map(|f| f.unwrap().path()).collect();
        // It may fall when it closes one that it has already written: it goes on with the rest.
        while !files.is_empty() {
            let made = Command::new("timeout")
                .args(["-k", "5", "600", "soffice", &format!("-env:UserInstallation=file://{}", d.join("profile").display()), "--headless", "--norestore", "--convert-to", "pdf", "--outdir"])
                .arg(d.join(k))
                .args(&files)
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_DISPLAY")
                .env("SAL_USE_VCLPLUGIN", "svp")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            assert!(made.is_ok(), "LibreOffice");
            let left = files.len();
            files.retain(|f| !f.with_extension("pdf").exists());
            assert!(files.len() < left, "LibreOffice does not open {files:?}");
        }
    }
    if let Ok(p) = std::env::var("SLIDES_KEEP") {
        for (k, f) in ["pptx", "odf"].iter().flat_map(|k| std::fs::read_dir(d.join(k)).unwrap().map(move |f| (k, f.unwrap().path()))) {
            std::fs::copy(&f, format!("{p}/{k}-{}", f.file_name().unwrap().to_string_lossy())).unwrap();
        }
    }
    // The letters of each page: the lines may be cut elsewhere.
    let said = |k: &str, seed: u64| {
        let f = d.join(format!("{k}/{seed}.pdf"));
        let o = Command::new("pdftotext").arg(&f).arg("-").output().unwrap();
        assert!(o.status.success(), "{} was not opened", f.display());
        String::from_utf8_lossy(&o.stdout).split('\u{c}').map(|p| {
            // Without the digits, for the minute may change. What some fields say of the file and of the slides without a name is not the same in the two.
            let p: String = p.split_whitespace().collect();
            let p = [".pptx", ".odp", "Diapositiva", "Slide"].iter().fold(p, |p, w| p.replace(w, ""));
            let mut v: Vec<char> = p.chars().filter(|c| c.is_alphabetic()).collect();
            v.sort_unstable();
            v.into_iter().collect::<String>()
        }).collect::<Vec<_>>()
    };
    let other: Vec<String> = seeds.iter().filter_map(|(seed, drawing)| {
        let (a, b) = (said("pptx", *seed), said("odf", *seed));
        // It turns the letters that PowerPoint piles up, on top of others that say the same, and `pdftotext`
        // only tells those once.
        let mut q = ooxml::Package::from_bytes(std::fs::read(d.join(format!("pptx/{seed}.pptx"))).unwrap()).unwrap();
        let names: Vec<String> = q.names().filter(|n| n.starts_with("ppt/slides/slide")).map(String::from).collect();
        let piled = names.iter().any(|n| String::from_utf8_lossy(&q.part(n).unwrap()).contains("wordArtVert"));
        // In ODG it also writes what the dimension lines measure and calls the pages by another name.
        let same = |a: &String, b: &String| *drawing || piled || a == b;
        let k = a.iter().zip(&b).position(|(a, b)| !same(a, b)).or((a.len() != b.len()).then_some(a.len().min(b.len())))?;
        Some(format!("{seed}: page {k} of {} and {}\n  {:?}\n  {:?}", a.len(), b.len(), a.get(k), b.get(k)))
    }).collect();
    assert!(other.is_empty(), "{}", other.join("\n"));
}
