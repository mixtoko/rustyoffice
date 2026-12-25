//! An equation in the text of a shape: what PowerPoint writes among the runs of a paragraph (`a14:m`). For the
//! text it is a single letter, [`MARK`]; what it says is for the `equations` crate.
use crate::tree::{Child, Elem, Tree};
use crate::xml::Node;

/// What an equation is in the logical text of a paragraph.
pub const MARK: char = '\u{1}';
pub const SPACE_A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";
pub const SPACE_MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

fn math(n: &str) -> bool {
    matches!(n, "oMath" | "oMathPara")
}
/// The `a14:m` of a child of a paragraph, if it is an equation: by itself, or as one of the alternatives.
pub fn of_elem(e: &Elem) -> Option<&Elem> {
    let own = |e: &Elem| e.is("m") && e.elems().any(|c| math(c.local()));
    match e.local() {
        "m" => Some(e).filter(|e| own(e)),
        "AlternateContent" => e.elems().filter(|c| c.is("Choice")).flat_map(|c| c.elems()).find(|m| own(m)),
        _ => None,
    }
}
/// The same in what has been read.
pub fn of_node(n: &Node) -> Option<&Node> {
    let own = |n: &Node| n.is("m") && n.children.iter().any(|c| math(&c.name));
    match &*n.name {
        "m" => Some(n).filter(|n| own(n)),
        "AlternateContent" => n.all_items("Choice").flat_map(|c| &c.children).find(|m| own(m)),
        _ => None,
    }
}
/// Whether some paragraph inside has an equation.
pub fn inside(e: &Elem) -> bool {
    e.elems().any(|c| e.is("p") && of_elem(c).is_some() || inside(c))
}
pub fn inside_node(n: &Node) -> bool {
    n.children.iter().any(|c| n.is("p") && of_node(c).is_some() || inside_node(c))
}
/// Whether these are the properties DrawingML gives to the letters of a run of an equation, and not those of
/// the equation, which have the same name with another prefix.
fn of_letters(e: &Elem) -> bool {
    e.is("rPr") && e.prefix() != "m" && !e.elems().any(|c| matches!(c.local(), "sty" | "scr" | "nor" | "lit" | "brk" | "aln"))
}
pub fn of_letters_node(n: &Node) -> bool {
    n.is("rPr") && !n.children.iter().any(|c| matches!(&*c.name, "sty" | "scr" | "nor" | "lit" | "brk" | "aln"))
}
/// The properties of the letters of an equation: those of its first run that says some.
pub fn letters(m: &Node) -> Option<&Node> {
    let mut found = None;
    m.walk(&mut |r| {
        if found.is_none() && r.is("r") {
            found = r.children.iter().rfind(|c| of_letters_node(c) && (c.has_attributes() || !c.children.is_empty()));
        }
    });
    found
}
pub fn letters_elem(m: &Elem) -> Option<&Elem> {
    let mut found = None;
    m.walk(&mut |r| {
        if found.is_none() && r.is("r") {
            found = r.elems().rfind(|c| of_letters(c));
        }
    });
    found
}
/// What an equation takes from the look of the letters around it: their size and their colour.
const FILLS: [&str; 5] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill"];
/// Changes the look of its letters. Only the size and the colour count: an equation has a font of its own.
pub fn dress(a: &mut Tree, run: &mut Elem, change: &mut dyn FnMut(&mut Tree, &mut Elem)) {
    let Some(first) = of_elem(run).and_then(letters_elem) else { return };
    let mut look = first.clone();
    change(a, &mut look);
    let size = look.attr("sz");
    let fill = look.elems().find(|c| FILLS.contains(&c.local())).cloned();
    if size == first.attr("sz") && fill.as_ref() == first.elems().find(|c| FILLS.contains(&c.local())) {
        return;
    }
    run.walk_mut(&mut |r| {
        if !of_letters(r) {
            return;
        }
        match &size {
            Some(v) => r.set_attr("sz", v),
            None => r.remove_attr("sz"),
        }
        FILLS.iter().for_each(|k| {
            r.remove(k);
        });
        if let Some(f) = &fill {
            let f = a.copy(f);
            crate::tree::insert(r, f, crate::text_edit::RPR_ORDER);
        }
    });
}

/// Of a shape written twice, for who knows what is in it (`a14`) and as something else for who does not, the
/// first one. It may have no equation any more.
pub fn in_pair(pair: &Elem) -> Option<&Elem> {
    let choice = pair.child("Choice").filter(|c| pair.is("AlternateContent") && c.attr("Requires").as_deref() == Some("a14"))?;
    let mut all = choice.elems();
    let shape = all.next().filter(|s| matches!(s.local(), "sp" | "grpSp"))?;
    all.next().is_none().then_some(shape)
}
pub fn in_pair_mut(pair: &mut Elem) -> Option<&mut Elem> {
    in_pair(pair)?;
    pair.child_mut("Choice")?.elems_mut().next()
}
/// The same in what has been read.
pub fn in_pair_node(pair: &Node) -> Option<&Node> {
    let choice = pair.child("Choice").filter(|c| pair.is("AlternateContent") && c.attr("Requires") == Some("a14"))?;
    match choice.children.as_slice() {
        [s] if s.is("sp") || s.is("grpSp") => Some(s),
        _ => None,
    }
}
/// A shape written twice, with its equations and as a picture for who does not know them: the first one, with
/// the number of the pair and what the pair declared.
pub fn unwrapped(pair: &Elem) -> Option<Elem> {
    if !pair.is("AlternateContent") {
        return None;
    }
    let choice = pair.child("Choice")?;
    if choice.attr("Requires").as_deref() != Some("a14") {
        return None;
    }
    let mut all = choice.elems();
    let shape = all.next().filter(|s| matches!(s.local(), "sp" | "grpSp" | "graphicFrame") && inside(s))?;
    if all.next().is_some() {
        return None;
    }
    Some(alone(pair, choice, shape))
}
/// The one of [`in_pair`] out of its pair, in the same way.
pub fn taken_out(pair: &Elem) -> Option<Elem> {
    Some(alone(pair, pair.child("Choice")?, in_pair(pair)?))
}
fn alone(pair: &Elem, choice: &Elem, shape: &Elem) -> Elem {
    let mut s = shape.clone();
    s.id = pair.id;
    for (k, v) in pair.list().into_iter().chain(choice.list()).filter(|(k, v)| k.starts_with("xmlns:") && *v != SPACE_MC) {
        if s.plain_attr(k).is_none() {
            s.set_attr(k, &crate::xml::unescape(v.as_bytes()));
        }
    }
    s
}
/// The pair of a shape with equations and what is seen in its place.
pub fn wrapped(a: &mut Tree, shape: Elem, instead: Option<Elem>) -> Elem {
    let mut pair = a.from_text(&format!("<mc:AlternateContent xmlns:mc=\"{SPACE_MC}\"><mc:Choice xmlns:a14=\"{SPACE_A14}\" Requires=\"a14\"/><mc:Fallback/></mc:AlternateContent>"));
    let mut parts = pair.elems_mut();
    if let Some(c) = parts.next() {
        c.children.push(Child::E(shape));
    }
    if let Some(f) = parts.next() {
        f.children.extend(instead.map(Child::E));
    }
    drop(parts);
    pair
}

#[cfg(test)]
mod tests {
    use super::*;
    const M: &str = "xmlns:m=\"m\" xmlns:a=\"a\" xmlns:a14=\"b\"";

    #[test]
    fn an_equation_is_one_letter_of_its_paragraph() {
        let x = format!("<a:p {M}><a:r><a:t>x </a:t></a:r><a14:m><m:oMath><m:r><a:rPr sz=\"2400\"/><m:t>y</m:t></m:r></m:oMath></a14:m><a14:m/><mc:AlternateContent><mc:Choice Requires=\"a14\"><a14:m><m:oMath/></a14:m></mc:Choice></mc:AlternateContent></a:p>");
        let t = Tree::read(x.as_bytes()).unwrap();
        assert_eq!(crate::text_edit::logical(&t.root), "x \u{1}\u{1}");
        assert_eq!(t.root.elems().map(crate::text_edit::child_len).collect::<Vec<_>>(), [2, 1, 0, 1]);
        assert!(inside(&t.root) && inside_node(&Node::read(x.as_bytes()).unwrap()));
    }
    #[test]
    fn its_letters_take_a_size_and_a_colour() {
        let x = format!("<a14:m {M}><m:oMath><m:f><m:num><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><a:rPr i=\"1\"><a:latin typeface=\"Cambria Math\"/></a:rPr><m:t>1</m:t></m:r></m:num><m:den><m:r><a:rPr/><m:t>2</m:t></m:r></m:den></m:f></m:oMath></a14:m>");
        let mut t = Tree::read(x.as_bytes()).unwrap();
        let mut e = t.root.clone();
        dress(&mut t, &mut e, &mut |a, r| crate::text_edit::apply(a, r, &crate::text_edit::TextFormat::Font("Arial".into()), "a"));
        assert_eq!(e, t.root);
        for f in [crate::text_edit::TextFormat::Size(30.), crate::text_edit::TextFormat::Color(Some(0xFF0000))] {
            dress(&mut t, &mut e, &mut |a, r| crate::text_edit::apply(a, r, &f, "a"));
        }
        let mut s = String::new();
        e.write(&mut s);
        assert_eq!((s.matches("sz=\"3000\"").count(), s.matches("FF0000").count(), s.matches("Cambria").count(), s.matches("m:sty").count()), (2, 2, 1, 1), "{s}");
    }
    #[test]
    fn a_pair_gives_its_shape() {
        let x = format!("<mc:AlternateContent xmlns:mc=\"{SPACE_MC}\"><mc:Choice xmlns:a14=\"{SPACE_A14}\" Requires=\"a14\"><p:sp><p:txBody><a:p><a14:m><m:oMath/></a14:m></a:p></p:txBody></p:sp></mc:Choice><mc:Fallback><p:sp/></mc:Fallback></mc:AlternateContent>");
        let t = Tree::read(x.as_bytes()).unwrap();
        let s = unwrapped(&t.root).unwrap();
        assert!(s.is("sp") && s.id == t.root.id && s.plain_attr("xmlns:a14").as_deref() == Some(SPACE_A14));
        // Of another program, or with more in it, it stays as it is.
        for other in [x.replace("\"a14\"", "\"p14\""), x.replace("<p:sp><p:txBody>", "<p:sp/><p:sp><p:txBody>"), x.replace("<m:oMath/>", "")] {
            assert!(unwrapped(&Tree::read(other.as_bytes()).unwrap().root).is_none());
        }
    }
}
