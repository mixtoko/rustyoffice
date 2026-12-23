//! Presentations without any slide, as many templates are: they are opened with a blank one.
use super::*;

/// Whether it says that it has no slides. One that has lost them (in its list or in its folder) is
/// damaged, and it is not one of these.
fn has_none(q: &mut Package) -> bool {
    let read = |q: &mut Package| -> Option<bool> {
        let part = q.primary().ok()?;
        let x = Tree::read(&q.part(&part).ok()?).ok()?;
        let listed = x.root.child("sldIdLst").is_some_and(|l| l.elems().next().is_some());
        Some(x.root.is("presentation") && !listed && !q.relationships(&part).values().any(|r| r.kind == "slide"))
    };
    read(q).unwrap_or(false)
}

/// A presentation that has no slides, with a blank one of its first layout. `None` if it is not
/// one, or it is not known how.
pub fn with_a_slide(q: &mut Package) -> Option<Vec<u8>> {
    if !q.names().any(|n| n.starts_with("ppt/")) || !has_none(q) {
        return None;
    }
    let mut e = Editor::from_package(Package::from_bytes(q.write().ok()?).ok()?).ok()?;
    e.new_slide(None, 0).ok()?;
    e.bytes().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one of the program without its slide.
    fn none() -> Package {
        let mut e = Editor::blank();
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        for (part, tag, kind) in [("ppt/presentation.xml", "sldIdLst", ""), ("ppt/_rels/presentation.xml.rels", "", "/slide")] {
            let mut t = Tree::read(&q.part(part).unwrap()).unwrap();
            t.root.children.retain(|c| !matches!(c, Child::E(e) if e.is(tag) || !kind.is_empty() && e.attr("Type").is_some_and(|t| t.ends_with(kind))));
            q.set(part, t.write());
        }
        q
    }

    #[test]
    fn opened_with_a_blank_slide() {
        let mut q = none();
        let mut f = Fonts::default();
        assert!(crate::read(&mut q, &mut f, &mut |_| {}).unwrap().pages.is_empty());
        let b = with_a_slide(&mut q).unwrap();
        let mut e = Editor::new(b.clone()).unwrap();
        assert_eq!((e.num(), e.layout_of(0), e.is_modified()), (1, Some(0), false));
        assert_eq!(crate::read(&mut Package::from_bytes(b.clone()).unwrap(), &mut f, &mut |_| {}).unwrap().pages.len(), 1);
        // Only once, and not to those that have.
        assert!(with_a_slide(&mut Package::from_bytes(b).unwrap()).is_none());
    }

    #[test]
    fn a_damaged_one_is_left_alone() {
        // A list with something that is not found, or slides that are in no list.
        let change = |part: &str, a: &str, b: &str| {
            let mut q = none();
            let x = String::from_utf8(q.part(part).unwrap()).unwrap();
            assert!(x.contains(a), "{x}");
            q.set(part, x.replacen(a, b, 1).into_bytes());
            with_a_slide(&mut q).is_none()
        };
        assert!(change("ppt/presentation.xml", "<p:sldSz", "<p:sldIdLst><p:sldId id=\"256\" r:id=\"rId900\"/></p:sldIdLst><p:sldSz"));
        assert!(change("ppt/presentation.xml", "</p:presentation>", ""));
        let lost = format!("<Relationship Id=\"rId900\" Type=\"{}/slide\" Target=\"slides/slide9.xml\"/></Relationships>", crate::template::REL);
        assert!(change("ppt/_rels/presentation.xml.rels", "</Relationships>", &lost));
        // Without layouts there is no slide to put.
        assert!(change("ppt/presentation.xml", "sldMasterIdLst", "other"));
    }
}
