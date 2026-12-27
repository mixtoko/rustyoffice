//! Changing the text of the shapes of a sheet, or how it looks, without losing the rest of what the
//! file says of it: each run and each paragraph that is not touched stays as it was.
use crate::edit::{Editor, R};
use crate::objects::anchor;
use crate::shapes::{Place, Shape};
use crate::{Content, Workbook};
use ooxml::light_sort::LightSort as _;
use ooxml::text_changes::changes;
use ooxml::text_edit::{self as text, BodyPos, ParaFormat, TextFormat};
use ooxml::theme::Theme;
use ooxml::tree::{insert, Child, Elem, Tree};
use ooxml::xml::Node;
use std::ops::Range;

const ORDER: &[&str] = &["nvSpPr", "spPr", "style", "txBody", "extLst"];

/// The text of a part of a paragraph, as `ooxml::chart::dml_text` reads it: also that of what cannot
/// be edited here, such as an equation.
fn shown(e: &Elem) -> String {
    let mut s = String::new();
    e.walk(&mut |x| {
        if x.is("t") {
            s.push_str(&x.text());
        } else if x.is("br") {
            s.push('\n');
        }
    });
    s
}
fn all_shown(tx: &Elem) -> String {
    tx.elems().filter(|e| e.is("p")).map(shown).collect::<Vec<_>>().join("\n")
}
/// Where in the paragraphs a byte of the whole text is. If there it goes on with what says nothing, such as an
/// equation that is empty, it is before that or, with `after`, behind it.
fn place(tx: &Elem, mut at: usize, after: bool) -> BodyPos {
    let mut last = BodyPos::default();
    for (p, e) in tx.elems().filter(|e| e.is("p")).enumerate() {
        let mut i = 0;
        let mut rest = e.elems();
        while let Some(c) = rest.next() {
            let (n, own) = (shown(c).len(), text::child_len(c));
            if at <= n {
                i += if own == n { at } else if at == n { own } else { 0 };
                if after && at == n {
                    i += rest.take_while(|c| shown(c).is_empty()).map(text::child_len).sum::<usize>();
                }
                return BodyPos { p, i };
            }
            at -= n;
            i += own;
        }
        last = BodyPos { p, i };
        if at == 0 {
            return last;
        }
        at -= 1;
    }
    last
}
/// Where in the whole text there is something that is not letters, as an equation: it is changed as a whole or
/// not at all.
fn closed(tx: &Elem) -> Vec<Range<usize>> {
    let (mut v, mut at) = (vec![], 0);
    for e in tx.elems().filter(|e| e.is("p")) {
        for c in e.elems() {
            let n = shown(c).len();
            if n > 0 && (text::child_len(c) != n || ooxml::math_run::of_elem(c).is_some()) {
                v.push(at..at + n);
            }
            at += n;
        }
        at += 1;
    }
    v
}
/// What changes in the text, from the end. What is changed only in a part of what cannot be written in here is
/// left as it was.
fn changes_outside(tx: &Elem, old: &str, new: &str) -> Vec<(Range<usize>, Range<usize>)> {
    let closed = closed(tx);
    let mut v = changes(old, new);
    v.reverse();
    v.retain_mut(|(a, b)| {
        let k = closed.partition_point(|c| c.end <= a.start);
        let near = &closed[k..];
        if near.first().is_none_or(|c| c.start >= a.end.max(a.start + 1)) {
            return true;
        }
        // By letters: a word may be of both.
        let same = |v: &mut dyn Iterator<Item = (char, char)>| v.take_while(|(x, y)| x == y).map(|x| x.0.len_utf8()).sum::<usize>();
        let first = same(&mut old[a.clone()].chars().zip(new[b.clone()].chars()));
        (a.start, b.start) = (a.start + first, b.start + first);
        let last = same(&mut old[a.clone()].chars().rev().zip(new[b.clone()].chars().rev()));
        (a.end, b.end) = (a.end - last, b.end - last);
        near.iter().take_while(|c| c.start < a.end).all(|c| c.end <= a.start || a.start <= c.start && c.end <= a.end)
    });
    v
}
/// Writes `new` where it said `old`.
fn set_text(t: &mut Tree, tx: &mut Elem, old: &str, new: &str) {
    let pre = text::pre(tx);
    if !tx.elems().any(|e| e.is("p")) {
        let name = if pre.is_empty() { "p".to_string() } else { format!("{pre}:p") };
        let p = t.new(&name);
        tx.children.push(Child::E(p));
    }
    // Without any letter there is nothing left, not even an equation.
    if new.is_empty() || all_shown(tx) != old {
        text::replace(t, tx, BodyPos::default(), last_place(tx), new, &[], &pre);
        return;
    }
    // From the end, so that the places before stay the same.
    for (mut a, mut b) in changes_outside(tx, old, new) {
        // Letters after a word are only those: if a link ends in it, they are not in the link.
        if !a.is_empty() && new[b.clone()].starts_with(&old[a.clone()]) {
            (a, b) = (a.end..a.end, b.start + a.len()..b.end);
        }
        let (from, until) = (place(tx, a.start, !a.is_empty()), place(tx, a.end, false));
        if b.is_empty() {
            text::delete(t, tx, from, until, &pre);
        } else if a.is_empty() {
            // Its lines are as the letters before them, and not as those that they push away.
            let look = if from.i > 0 && new[b.clone()].contains('\n') { text::look_of_new(tx, from) } else { None };
            let end = text::write(t, tx, from, &new[b], &[], &pre);
            if let Some(look) = look {
                text::format_with(t, tx, from, end, &pre, &mut |t, r| {
                    let name = std::mem::take(&mut r.name);
                    *r = t.copy(&look);
                    r.name = name;
                });
            }
        } else {
            text::replace(t, tx, from, until, &new[b], &[], &pre);
        }
    }
}
fn last_place(tx: &Elem) -> BodyPos {
    let p = text::para_count(tx).saturating_sub(1);
    BodyPos { p, i: text::len(tx, p) }
}
/// The level of each paragraph of a text, and if it has a bullet (1) or a number (2).
pub fn lists(body: &Node) -> impl Iterator<Item = (usize, u8)> + '_ {
    let sign = |n: &Node| n.children.iter().find_map(|c| match &*c.name {
        "buNone" => Some(0),
        "buChar" | "buBlip" => Some(1),
        "buAutoNum" => Some(2),
        _ => None,
    });
    body.children.iter().filter(|n| &*n.name == "p").map(move |p| {
        let look = p.child("pPr");
        let level = look.and_then(|x| x.attr("lvl")?.parse().ok()).unwrap_or(0).min(8);
        let own = look.and_then(sign);
        (level, own.or_else(|| sign(body.path(&["lstStyle", &format!("lvl{}pPr", level + 1)])?)).unwrap_or(0))
    })
}
/// Gives a look to some paragraphs, which are now like that.
pub fn set_paragraphs(t: &mut Tree, tx: &mut Elem, from: usize, until: usize, looks: &[ParaFormat], now: &[(usize, u8)], pre: &str) {
    for f in looks {
        text::paragraphs_with(t, tx, from, until, f.clone(), now, pre);
        // Without a list there is nothing in a sheet that says how far in each level is.
        if let ParaFormat::Level(d) = f {
            for (k, (level, _)) in now.iter().enumerate().filter(|x| x.1 .1 == 0) {
                let to = (*level as i32 + d).clamp(0, 8);
                if to != *level as i32 {
                    text::paragraphs_with(t, tx, from + k, from + k, ParaFormat::Indent { left: Some(36. * to as f32), first: None }, &[], pre);
                }
            }
        }
    }
}
fn set_look(t: &mut Tree, tx: &mut Elem, letters: &[TextFormat], paragraphs: &[ParaFormat], down: Option<Place>) {
    let pre = text::pre(tx);
    let end = last_place(tx);
    for f in letters {
        text::format_value(t, tx, BodyPos::default(), end, f, &pre);
    }
    if !paragraphs.is_empty() {
        let now: Vec<_> = lists(&tx.to_node()).collect();
        set_paragraphs(t, tx, 0, end.p, paragraphs, &now, &pre);
    }
    if let (Some(d), Some(b)) = (down, tx.child_mut("bodyPr")) {
        b.set_attr("anchor", ["t", "ctr", "b"][d as usize]);
    }
}

/// Changes in a shape of the file its text and what is another in all its letters. False if the
/// file does not have its text, or if it is bent in another way: then all of it is to be written.
pub(crate) fn change(t: &mut Tree, x: &mut Elem, old: &Shape, new: &Shape) -> bool {
    let Some(tx) = x.child_mut("txBody") else { return false };
    let mut paint = (old.color != new.color).then_some(new.color);
    if old.warp != new.warp {
        // Only another colour, the same for all of the letters?
        let (Some(a), Some(b)) = (&old.warp, &new.warp) else { return false };
        let Some((c, _)) = b.fill.filter(|f| f.0 == f.1) else { return false };
        if (ooxml::word_art::Warp { fill: b.fill, ..a.clone() }) != *b {
            return false;
        }
        paint = Some(c);
    }
    if old.text != new.text {
        set_text(t, tx, &old.text, &new.text);
    }
    let mut letters = vec![];
    letters.extend(paint.map(|c| TextFormat::Color(Some(c))));
    letters.extend((old.size != new.size).then_some(TextFormat::Size(new.size)));
    letters.extend((old.bold != new.bold).then_some(TextFormat::Bold(new.bold)));
    letters.extend((old.italic != new.italic).then_some(TextFormat::Italic(new.italic)));
    let side = (old.across != new.across).then_some(ParaFormat::Align(new.across as u8));
    set_look(t, tx, &letters, side.as_slice(), (old.down != new.down).then_some(new.down));
    true
}

/// Gives a look to the text of a shape, or of all those of a group. Returns whether there was any.
fn dress(t: &mut Tree, x: &mut Elem, theme: &Theme, letters: &[TextFormat], paragraphs: &[ParaFormat], down: Option<Place>) -> bool {
    if x.is("grpSp") {
        let mut any = false;
        x.elems_mut().for_each(|e| any |= dress(t, e, theme, letters, paragraphs, down));
        return any;
    }
    if !x.is("sp") {
        return false;
    }
    if x.child("txBody").is_none() {
        // For what is written later.
        let s = Shape::read(&x.to_node(), theme);
        if s.line {
            return false;
        }
        let body = t.from_text(&s.body());
        insert(x, body, ORDER);
    }
    if let Some(tx) = x.child_mut("txBody") {
        set_look(t, tx, letters, paragraphs, down);
    }
    true
}

impl Content {
    /// The first shape in it that has or can have text.
    pub fn with_text(&self) -> Option<&Shape> {
        match self {
            Content::Shape(s) => (!s.line).then_some(s),
            Content::Group(v) => {
                let all = || v.iter().filter_map(|x| x.1.with_text());
                all().find(|s| !s.text.is_empty()).or_else(|| all().next())
            }
            _ => None,
        }
    }
}
impl crate::Object {
    /// Whether it is a SmartArt, which is only seen.
    pub fn is_art(&self) -> bool {
        self.art
    }
    /// The same, if it can be changed: the text of a SmartArt cannot.
    pub fn with_text(&self) -> Option<&Shape> {
        self.content.with_text().filter(|_| !self.art)
    }
}
impl Editor {
    /// Gives a look to all the text of several shapes, and of those inside groups, as one step:
    /// letters, paragraphs and height in the shape.
    pub fn format_shapes(&mut self, l: &mut Workbook, i: usize, items: &[usize], letters: &[TextFormat], paragraphs: &[ParaFormat], down: Option<Place>) -> R<()> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        let mut v: Vec<usize> = items.iter().copied().filter(|k| h.objects.get(*k).is_some_and(|o| o.with_text().is_some())).collect();
        v.light_sort();
        v.dedup();
        if v.is_empty() {
            return Err("Lo elegido no tiene texto".into());
        }
        let theme = l.styles.theme.clone();
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                s.touch_drawing(l, i, |t, h| {
                    let bad = "este objeto no se puede cambiar";
                    for n in v.iter().filter_map(|k| h.objects.get(*k)).map(|o| o.n) {
                        let drawn = |e: &Elem| e.is("sp") || e.is("grpSp");
                        let mut x = anchor(t, n).and_then(|e| crate::equations::held(e, drawn).cloned()).ok_or(bad)?;
                        dress(t, &mut x, &theme, letters, paragraphs, down);
                        *anchor(t, n).and_then(|e| crate::equations::held_mut(e, drawn)).ok_or(bad)? = x;
                    }
                    Ok(())
                })?;
                s.read_those_again(l, i, &v)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    const RICH: &str = "<a:bodyPr lIns=\"0\" anchor=\"b\"><a:spAutoFit/></a:bodyPr><a:lstStyle/><a:p><a:pPr algn=\"r\"><a:lnSpc><a:spcPct val=\"150000\"/></a:lnSpc></a:pPr><a:r><a:rPr lang=\"es-ES\" sz=\"1800\" b=\"1\"><a:latin typeface=\"Georgia\"/></a:rPr><a:t>Sales </a:t></a:r><a:r><a:rPr sz=\"900\" u=\"sng\"/><a:t>of the year</a:t></a:r></a:p><a:p><a:r><a:rPr i=\"1\"/><a:t>second</a:t></a:r><a:br/><a:r><a:rPr strike=\"sngStrike\"/><a:t>third</a:t></a:r><a:endParaRPr sz=\"700\"/></a:p>";

    /// Shapes with that text, in a new sheet.
    fn sheet(bodies: &[&str]) -> (Workbook, Editor) {
        let (mut l, mut e) = workbook(&["1"]);
        for (k, b) in bodies.iter().enumerate() {
            e.insert_shape(&mut l, 0, [10. + 200. * k as f64, 10., 150., 80.], &Shape::new("rect")).unwrap();
            e.touch_object(&mut l, 0, k, |t, n, _| {
                let b = t.from_text(&format!("<xdr:txBody xmlns:xdr=\"x\" xmlns:a=\"a\">{b}</xdr:txBody>"));
                *anchor(t, n)?.elems_mut().find(|e| e.is("sp"))?.child_mut("txBody")? = b;
                Some(())
            })
            .unwrap();
            e.read_again(&mut l, 0, k, 1).unwrap();
        }
        (l, e)
    }
    fn shape(l: &Workbook, k: usize) -> Shape {
        l.sheets[0].objects[k].content.with_text().unwrap().clone()
    }
    fn xml(e: &mut Editor, l: &Workbook) -> String {
        let b = e.bytes(l).unwrap();
        testdir::package::check("text of shapes", &b);
        String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap()
    }
    fn body(x: &str) -> &str {
        &x[x.find("<a:bodyPr").unwrap()..x.find("</xdr:txBody>").unwrap()]
    }

    #[test]
    fn another_text_keeps_the_rest() {
        let (mut l, mut e) = sheet(&[RICH]);
        assert_eq!(body(&xml(&mut e, &l)), RICH);
        let mut s = shape(&l, 0);
        assert_eq!(s.text, "Sales of the year\nsecond\nthird");
        // Two words far from each other, and a line more.
        s.text = "Sales of a year\nsecond\nnew\nthird one".into();
        e.change_shape(&mut l, 0, 0, &s).unwrap();
        assert_eq!(shape(&l, 0).text, s.text);
        let x = xml(&mut e, &l);
        let b = body(&x);
        for piece in ["<a:bodyPr lIns=\"0\" anchor=\"b\"><a:spAutoFit/></a:bodyPr>", "<a:spcPct val=\"150000\"/>", "<a:latin typeface=\"Georgia\"/></a:rPr><a:t>Sales </a:t>", "<a:rPr sz=\"900\" u=\"sng\"/><a:t>of a year</a:t>", "<a:rPr i=\"1\"/><a:t>second</a:t>", "<a:rPr i=\"1\"/><a:t>new</a:t>", "<a:rPr strike=\"sngStrike\"/><a:t>third one</a:t>"] {
            assert!(b.contains(piece), "{piece}: {b}");
        }
        e.undo(&mut l, false);
        assert_eq!(body(&xml(&mut e, &l)), RICH);
    }
    #[test]
    fn what_goes_after_a_link_is_not_in_it() {
        const LINK: &str = "<a:bodyPr/><a:p><a:r><a:rPr b=\"1\"><a:hlinkClick xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"\" action=\"ppaction://noaction\"/></a:rPr><a:t>The web</a:t></a:r></a:p>";
        for (text, linked) in [("The web and more", "The web"), ("The webs", "The web"), ("The web\nmore", "The web"), ("See The web", "The web"), ("The new web", "The new web")] {
            let (mut l, mut e) = sheet(&[LINK]);
            let mut s = shape(&l, 0);
            assert_eq!(s.text, "The web");
            s.text = text.into();
            e.change_shape(&mut l, 0, 0, &s).unwrap();
            assert_eq!(shape(&l, 0).text, text);
            let x = xml(&mut e, &l);
            let its: String = body(&x).split("<a:r>").skip(1).filter(|r| r.contains("hlinkClick")).map(|r| &r[r.find("<a:t>").unwrap() + 5..r.find("</a:t>").unwrap()]).collect();
            assert_eq!(its, linked, "{x}");
        }
    }
    #[test]
    fn another_colour_or_side_keeps_the_rest() {
        let (mut l, mut e) = sheet(&[RICH]);
        let s = shape(&l, 0);
        e.change_shape(&mut l, 0, 0, &Shape { color: 0xFF0000, down: Place::Middle, ..s }).unwrap();
        let x = xml(&mut e, &l);
        let b = body(&x);
        assert_eq!(b.matches("<a:srgbClr val=\"FF0000\"/>").count(), 6, "{b}");
        assert!(b.contains("sz=\"1800\" b=\"1\"") && b.contains("Georgia") && b.contains("algn=\"r\"") && b.contains("anchor=\"ctr\"") && b.contains("u=\"sng\"") && b.contains("spAutoFit"), "{b}");
        // Only the fill: nothing of the text.
        let (mut l, mut e) = sheet(&[RICH]);
        let s = shape(&l, 0);
        e.change_shape(&mut l, 0, 0, &Shape { fill: Some(1), ..s }).unwrap();
        assert_eq!(body(&xml(&mut e, &l)), RICH);
    }
    /// An equation in the text is shown with its letters: it stays, and what is around it changes.
    #[test]
    fn what_is_not_known_stays() {
        let odd = "<a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr b=\"1\"/><a:t>if </a:t></a:r><a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\"><m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:r><m:t>x+y</m:t></m:r></m:oMath></a14:m><a:r><a:rPr/><a:t> then</a:t></a:r></a:p>";
        let (mut l, mut e) = sheet(&[odd]);
        let mut s = shape(&l, 0);
        assert_eq!(s.text, "if x+y then");
        s.text = "when x+y then stop".into();
        e.change_shape(&mut l, 0, 0, &s).unwrap();
        assert_eq!(shape(&l, 0).text, s.text);
        let x = xml(&mut e, &l);
        assert!(x.contains("<a:rPr b=\"1\"/><a:t>when </a:t>") && x.contains("<m:t>x+y</m:t>") && x.contains("<a:t> then stop</a:t>"), "{x}");
        // Changed only in a part, and what is written against it.
        for (said, left) in [("when x+z then stop", "when x+y then stop"), ("when x*y then", "when x+y then"), ("so x+y!", "so x+y!"), ("x+y", "x+y"), ("x+y z", "x+y z"), ("ax+y z", "ax+y z"), ("ax2+y z", "ax+y z")] {
            s.text = said.into();
            e.change_shape(&mut l, 0, 0, &s).unwrap();
            assert_eq!(shape(&l, 0).text, left, "{said}");
            assert!(xml(&mut e, &l).contains("<m:t>x+y</m:t>"), "{said}");
            s.text = left.into();
        }
        // Taken out by itself, as any other letter, or with all the rest.
        let before = xml(&mut e, &l);
        for said in ["a z", ""] {
            s.text = said.into();
            e.change_shape(&mut l, 0, 0, &s).unwrap();
            assert_eq!(shape(&l, 0).text, said);
            assert!(!xml(&mut e, &l).contains("oMath"), "{said}");
            e.undo(&mut l, false);
            assert_eq!(xml(&mut e, &l), before);
        }
    }
    /// One that says nothing does not go with the words beside it.
    #[test]
    fn an_empty_equation_stays() {
        let odd = "<a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>ab </a:t></a:r><a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\"><m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"/></a14:m><a:r><a:t>cd</a:t></a:r></a:p>";
        for said in ["ab x", "x cd", "ab cd e", "ab xcd", "ab ", "cd"] {
            let (mut l, mut e) = sheet(&[odd]);
            let s = shape(&l, 0);
            e.change_shape(&mut l, 0, 0, &Shape { text: said.into(), ..s }).unwrap();
            assert_eq!(shape(&l, 0).text, said);
            assert!(xml(&mut e, &l).contains("oMath"), "{said}");
        }
    }
    #[test]
    fn several_at_once_and_groups() {
        let (mut l, mut e) = sheet(&[RICH, RICH, RICH]);
        e.insert_shape(&mut l, 0, [10., 200., 50., 0.], &Shape::new("line")).unwrap();
        let g = e.group_items(&mut l, 0, &[1, 2]).unwrap();
        let all: Vec<usize> = (0..l.sheets[0].objects.len()).collect();
        let before = xml(&mut e, &l);
        e.format_shapes(&mut l, 0, &all, &[TextFormat::Font("Lato".into()), TextFormat::Bold(false)], &[ParaFormat::Align(3)], Some(Place::Start)).unwrap();
        let x = xml(&mut e, &l);
        // Four runs and what is written at the end, in each of the three.
        assert_eq!((x.matches("Georgia").count(), x.matches("typeface=\"Lato\"").count(), x.matches("algn=\"just\"").count(), x.matches("anchor=\"t\"").count()), (0, 18, 6, 3), "{x}");
        assert_eq!((x.matches("sz=\"1800\"").count(), x.matches("u=\"sng\"").count(), x.matches("i=\"1\"").count()), (3, 3, 3), "{x}");
        assert!(l.is_group(0, g) && !shape(&l, 0).bold);
        e.undo(&mut l, false);
        assert_eq!(xml(&mut e, &l), before);
        assert!(shape(&l, 0).bold);
        // A line has no text.
        let line = l.sheets[0].objects.iter().position(|o| o.content.with_text().is_none()).unwrap();
        assert!(e.format_shapes(&mut l, 0, &[line, 99], &[TextFormat::Bold(true)], &[], None).is_err());
    }
    #[test]
    fn a_shape_without_text() {
        let (mut l, mut e) = sheet(&["", "<a:bodyPr/>"]);
        e.touch_object(&mut l, 0, 0, |t, n, _| Some(assert!(anchor(t, n)?.elems_mut().find(|e| e.is("sp"))?.remove("txBody")))).unwrap();
        e.read_again(&mut l, 0, 0, 1).unwrap();
        e.format_shapes(&mut l, 0, &[0, 1], &[TextFormat::Size(20.)], &[ParaFormat::Align(1)], None).unwrap();
        for k in 0..2 {
            let s = Shape { text: "now".into(), ..shape(&l, k) };
            e.change_shape(&mut l, 0, k, &s).unwrap();
        }
        assert_eq!((shape(&l, 0).text.as_str(), shape(&l, 0).size, shape(&l, 0).across), ("now", 20., Place::Middle));
        assert_eq!(shape(&l, 1).text, "now");
        testdir::package::check("empty shapes", &e.bytes(&l).unwrap());
    }
    /// The drawing is read once, and not for each shape.
    #[test]
    fn many_shapes_among_lines() {
        let (mut l, mut e) = sheet(&[RICH]);
        e.insert_shape(&mut l, 0, [10., 200., 50., 0.], &Shape::new("line")).unwrap();
        let x = xml(&mut e, &l);
        let (from, until) = (x.find("<xdr:twoCellAnchor").unwrap(), x.rfind("</xdr:wsDr>").unwrap());
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        q.set("xl/drawings/drawing1.xml", format!("{}{}{}", &x[..from], x[from..until].repeat(700), &x[until..]).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let all: Vec<usize> = (0..l.sheets[0].objects.len()).collect();
        assert_eq!(all.len(), 1400);
        let t = testdir::CpuTimer::start();
        e.format_shapes(&mut l, 0, &all, &[TextFormat::Italic(true)], &[], None).unwrap();
        assert!(t.elapsed().as_secs_f32() < 2., "{:?}", t.elapsed());
        for (k, o) in l.sheets[0].objects.iter().enumerate() {
            assert_eq!(o.content.with_text().map(|s| s.italic), (k % 2 == 0).then_some(true));
        }
    }
}
