//! The letters and paragraphs given to a placeholder of a master or of a layout are those of the
//! slides made from it, as in PowerPoint and LibreOffice: they go in its list style, which is what
//! the slides inherit, and not only in the text that shows them there.
use super::master::Class;
use super::*;
use text_edit::{ParaFormat, TextFormat};

/// Levels a list style has.
const LEVELS: usize = 9;
/// Those an empty body stands for: PowerPoint and LibreOffice show five.
const SHOWN: usize = 5;

/// What the slides inherit of a placeholder of this kind, in the master.
fn style_of(kind: &str) -> Option<&'static str> {
    match kind {
        "title" | "ctrTitle" => Some("titleStyle"),
        "dt" | "ftr" | "sldNum" | "hdr" => None,
        _ => Some("bodyStyle"),
    }
}
fn level_name(n: usize) -> String {
    format!("lvl{}pPr", n + 1)
}
/// The levels of the paragraphs from one to another, without repeats; those of an empty body, all
/// that it stands for if `every`.
fn levels(tx: &Elem, from: usize, until: usize, every: bool) -> Vec<usize> {
    let p: Vec<&Elem> = tx.elems().filter(|e| e.is("p")).collect();
    if every && p.iter().all(|p| text_edit::logical(p).is_empty()) {
        return (0..SHOWN).collect();
    }
    let mut v: Vec<usize> = p.iter().take(until.saturating_add(1)).skip(from).map(|p| p.child("pPr").and_then(|x| x.attr("lvl")).and_then(|l| l.parse().ok()).unwrap_or(0).min(LEVELS - 1)).collect();
    v.sort_unstable();
    v.dedup();
    v
}
/// Changes a level of a list style, as the `pPr` of a paragraph, making it if there is none.
fn change_level(a: &mut Tree, list: &mut Elem, n: usize, pre: &str, f: &mut dyn FnMut(&mut Tree, Elem) -> Elem) {
    let name = |l: &str| if pre.is_empty() { l.to_string() } else { format!("{pre}:{l}") };
    let l = level_name(n);
    let mut e = list.child(&l).cloned().unwrap_or_else(|| a.new(&name(&l)));
    e.name = name("pPr").into();
    let mut e = f(a, e);
    e.name = name(&l).into();
    match list.child_mut(&l) {
        Some(x) => *x = e,
        None => {
            let order: Vec<String> = std::iter::once("defPPr".into()).chain((0..LEVELS).map(level_name)).chain(["extLst".into()]).collect();
            insert(list, e, &order.iter().map(String::as_str).collect::<Vec<_>>());
        }
    }
}

impl Editor {
    /// `f` changes each level of the style the slides inherit from this placeholder. Nothing is
    /// done on a slide, or in what is not a placeholder.
    fn inherited_levels(&mut self, i: usize, shape: u32, body: u32, (from, until, every): (usize, usize, bool), f: &mut dyn FnMut(&mut Tree, usize, Elem, &str) -> Elem) -> R<()> {
        let class = i.checked_sub(MASTER).and_then(|k| self.state.infos.get(k)).map(|x| x.class);
        let Some(class @ (Class::Master | Class::Layout)) = class else { return Ok(()) };
        self.make(None, |e| {
            let x = &mut e.touch(i)?.0;
            let pa = prefix(&mut x.root, A, "a");
            let s = Self::shape_mut(x, shape)?;
            let Some((kind, _)) = placeholder_of(s) else { return Ok(()) };
            let Some(tx) = s.child("txBody").filter(|t| t.id == body) else { return Ok(()) };
            let levels = levels(tx, from, until, every && style_of(&kind) == Some("bodyStyle") && kind != "subTitle");
            let styles = style_of(&kind).filter(|_| class == Class::Master).filter(|_| x.root.child("txStyles").is_some());
            // The style of the master itself, and what the shape says over it.
            if let Some(k) = styles {
                let t = x.root.child("txStyles").and_then(|t| t.child(k)).cloned();
                let mut t = t.unwrap_or_else(|| {
                    let pre = x.root.prefix().to_string();
                    x.new(&if pre.is_empty() { k.to_string() } else { format!("{pre}:{k}") })
                });
                for n in &levels {
                    change_level(x, &mut t, *n, &pa, &mut |a, l| f(a, *n, l, &pa));
                }
                let all = x.root.child_mut("txStyles").ok_or("el patrón está dañado")?;
                match all.child_mut(k) {
                    Some(old) => *old = t,
                    None => insert(all, t, &["titleStyle", "bodyStyle", "otherStyle", "extLst"]),
                }
            }
            let own = Self::shape_mut(x, shape)?.child("txBody").and_then(|t| t.child("lstStyle")).cloned();
            let mut own = own.unwrap_or_else(|| x.new(&if pa.is_empty() { "lstStyle".into() } else { format!("{pa}:lstStyle") }));
            let mut changed = false;
            for n in levels {
                if styles.is_none() || own.child(&level_name(n)).is_some() {
                    changed = true;
                    change_level(x, &mut own, n, &pa, &mut |a, l| f(a, n, l, &pa));
                }
            }
            if let Some(tx) = Self::shape_mut(x, shape)?.child_mut("txBody").filter(|_| changed) {
                match tx.child_mut("lstStyle") {
                    Some(old) => *old = own,
                    None => insert(tx, own, &["bodyPr", "lstStyle", "p"]),
                }
            }
            Ok(())
        })
    }
    /// The letters of a placeholder of a master, for the slides too.
    pub(super) fn inherited_letters(&mut self, i: usize, shape: u32, body: u32, from: usize, until: usize, v: &[TextFormat]) -> R<()> {
        // A link is of the text that has it, and without a format of its own there is still the style.
        let v: Vec<&TextFormat> = v.iter().filter(|f| !matches!(f, TextFormat::Link(_) | TextFormat::Clear)).collect();
        // One size for every level would leave them all alike.
        let sized = |f: &&TextFormat| matches!(f, TextFormat::Size(_));
        for (v, every) in [(v.iter().copied().filter(sized).collect::<Vec<_>>(), false), (v.iter().copied().filter(|f| !sized(f)).collect(), true)] {
            if v.is_empty() {
                continue;
            }
            self.inherited_levels(i, shape, body, (from, until, every), &mut |a, _, mut l, pa| {
                let mut r = l.child("defRPr").cloned().unwrap_or_else(|| a.new(&if pa.is_empty() { "defRPr".into() } else { format!("{pa}:defRPr") }));
                v.iter().for_each(|f| text_edit::apply(a, &mut r, f, pa));
                match l.child_mut("defRPr") {
                    Some(old) => *old = r,
                    None => insert(&mut l, r, text_edit::PPR_ORDER),
                }
                l
            })?;
        }
        Ok(())
    }
    /// The same with its paragraphs.
    pub(super) fn inherited_paragraphs(&mut self, i: usize, shape: u32, body: u32, from: usize, until: usize, f: &ParaFormat, current: &[(usize, u8)]) -> R<()> {
        if matches!(f, ParaFormat::Level(_)) {
            return Ok(());
        }
        let every = !matches!(f, ParaFormat::Indent { .. });
        self.inherited_levels(i, shape, body, (from, until, every), &mut |a, n, l, pa| {
            let bullet = current.iter().find(|c| c.0 == n).or(current.first()).map_or(0, |c| c.1);
            let name = |l: &str| if pa.is_empty() { l.to_string() } else { format!("{pa}:{l}") };
            let (mut tx, mut p) = (a.new(&name("txBody")), a.new(&name("p")));
            p.children.push(Child::E(l));
            tx.children.push(Child::E(p));
            text_edit::paragraphs_with(a, &mut tx, 0, 0, f.clone(), &[(n, bullet)], pa);
            tx.child("p").and_then(|p| p.child("pPr")).cloned().unwrap_or_else(|| a.new(&name("pPr")))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::Fonts;

    fn blank() -> Editor {
        let mut e = Editor::blank();
        e.ensure_masters();
        e
    }
    /// The place, the shape and the body of a placeholder.
    fn at(e: &mut Editor, i: usize, kind: &str) -> (u32, u32) {
        let (_, v) = e.draw(i, &mut Fonts::default()).unwrap();
        let s = v.iter().find(|s| s.placeholder.as_deref() == Some(kind)).unwrap();
        (s.id, s.text.as_ref().unwrap().body)
    }
    fn letters(e: &mut Editor, i: usize, kind: &str, v: &[TextFormat]) {
        let (s, b) = at(e, i, kind);
        let end = e.text_end(i, b);
        e.format_values(i, s, b, BodyPos::default(), end, v).unwrap();
    }
    fn part(e: &mut Editor, n: &str) -> String {
        let b = e.bytes().unwrap();
        String::from_utf8(Package::from_bytes(b).unwrap().part(n).unwrap()).unwrap()
    }
    fn between<'a>(s: &'a str, a: &str, b: &str) -> &'a str {
        let k = s.find(a).unwrap_or_else(|| panic!("{a} in {s}"));
        &s[k..k + s[k..].find(b).unwrap()]
    }
    const M: &str = "ppt/slideMasters/slideMaster1.xml";

    #[test]
    fn letters_of_the_master_are_those_of_the_slides() {
        let mut e = blank();
        letters(&mut e, MASTER, "title", &[TextFormat::Bold(true), TextFormat::Color(Some(0xC00000)), TextFormat::Font("Georgia".into())]);
        let m = part(&mut e, M);
        let t = between(&m, "<p:titleStyle>", "</p:titleStyle>");
        assert!(t.contains(r#"b="1""#) && t.contains("C00000") && t.contains("Georgia") && t.contains(r#"sz="4400""#), "{t}");
        assert!(!between(&m, "<p:bodyStyle>", "</p:bodyStyle>").contains("C00000"));
        // On a slide, only its own text.
        letters(&mut e, 0, "ctrTitle", &[TextFormat::Italic(true)]);
        assert!(!part(&mut e, M).contains(r#" i="1""#));
        // It is one step.
        e.undo(false);
        e.undo(false);
        assert!(!part(&mut e, M).contains("C00000"));
    }

    #[test]
    fn letters_of_a_layout_stay_in_it() {
        let mut e = blank();
        letters(&mut e, MASTER + 1, "ctrTitle", &[TextFormat::Italic(true)]);
        let l = part(&mut e, "ppt/slideLayouts/slideLayout1.xml");
        let t = between(&l, "ctrTitle", "</a:lstStyle>");
        assert!(t.contains(r#"<a:lvl1pPr algn="ctr">"#) && t.contains(r#" i="1""#) && t.contains(r#"sz="6000""#), "{t}");
        assert!(!part(&mut e, M).contains(r#" i="1""#));
    }

    #[test]
    fn paragraphs_and_footers() {
        let mut e = blank();
        let (s, b) = at(&mut e, MASTER, "body");
        e.paragraphs(MASTER, s, b, 0, 0, ParaFormat::Sign('►'), &[(0, 1)]).unwrap();
        e.paragraphs(MASTER, s, b, 0, 0, ParaFormat::Align(1), &[(0, 1)]).unwrap();
        letters(&mut e, MASTER, "ftr", &[TextFormat::Size(9.)]);
        let m = part(&mut e, M);
        let t = between(&m, "<p:bodyStyle>", "</a:lvl1pPr>");
        assert!(t.contains(r#"<a:buChar char="►"/><a:defRPr"#) && t.contains(r#"algn="ctr""#) && t.contains(r#"marL="228600""#), "{t}");
        let t = between(&m, r#"type="ftr""#, "</a:lstStyle>");
        assert!(t.contains(r#"sz="900""#), "{t}");
    }
}
