//! Shapes over the cells of a workbook, as Excel writes them.
use super::*;
use ooxml::tree::{Child, Elem, Tree};

/// What some shape refers to.
pub enum Target {
    /// Which of the media it is.
    Picture(usize),
    Link(String),
    /// Which of the charts.
    Chart(usize),
}
/// The shape with the prefixes `xdr`, `a` and `r`, that nothing in it declares, and what its
/// identifiers are of. `None` if it has something that a workbook has no place for.
pub fn shape(f: &Shape, media: usize) -> Option<(String, Vec<(String, Target)>)> {
    let names: Vec<String> = (0..media).map(|m| m.to_string()).collect();
    let mut ctx = Ctx::new(Rels::default(), &names);
    let mut x = Xml::default();
    // A connector ends in the shapes that go with it.
    ctx.reserve(std::slice::from_ref(f));
    super::shape(&mut x, f, &mut ctx, Role::Normal);
    let mut t = Tree::read(format!("<x {NS}>{}</x>", x.0).as_bytes()).ok()?;
    let mut links = HashMap::new();
    let mut targets = vec![];
    for (i, (kind, to, external)) in ctx.rels.0.into_iter().enumerate() {
        let id = format!("rId{}", i + 1);
        match (kind.as_str(), external) {
            ("image", false) => targets.push((id, Target::Picture(to.parse().ok()?))),
            ("chart", false) => {
                let n: usize = to.rsplit_once("chart")?.1.strip_suffix(".xml")?.parse().ok()?;
                targets.push((id, Target::Chart(n.checked_sub(1)?)));
            }
            ("hyperlink", true) => {
                links.insert(id, to);
            }
            // A link to another slide.
            _ => {}
        }
    }
    let mut used = HashSet::new();
    t.root.walk_mut(&mut |e| {
        e.children.retain(|c| {
            let Child::E(e) = c else { return true };
            let link = e.is("hlinkClick") || e.is("hlinkHover") || e.is("hlinkMouseOver");
            let id = e.attr("r:id").filter(|id| links.contains_key(id));
            if link && id.is_some() {
                used.extend(id);
                return true;
            }
            // What is only of a slide: its place in the layout and its actions.
            !(link || &*e.name == "p:nvPr")
        });
        // What a slide takes for granted, a sheet does not.
        if (e.is("rPr") || e.is("endParaRPr")) && e.attr("sz").is_none() {
            e.set_attr("sz", "1800");
        }
        if let Some(n) = e.name.strip_prefix("p:") {
            e.name = format!("xdr:{n}").into();
        }
    });
    let e: &Elem = t.root.elems().next()?;
    if !e.undeclared().iter().all(|p| ["xdr", "a", "r"].contains(p)) {
        return None;
    }
    let mut xml = String::new();
    e.write(&mut xml);
    targets.extend(links.into_iter().filter(|l| used.contains(&l.0)).map(|(id, to)| (id, Target::Link(to))));
    Some((xml, targets))
}
