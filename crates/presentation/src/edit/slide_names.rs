//! The parts of the slides with the number of their place, as PowerPoint names them. LibreOffice looks for the
//! slides of a custom show by the number in the name of their part: with one missing it closes, or shows others.
use super::*;
use std::collections::HashMap;

/// The file with its slides in order, or nothing if there are no custom shows, they are already so, or it
/// cannot be done.
pub(super) fn in_order(b: &Arc<Vec<u8>>) -> Option<Vec<u8>> {
    let mut q = Package::from_shared(b.clone()).ok()?;
    let main = q.primary().ok()?;
    let x = q.xml(&main).ok()?;
    x.child("custShowLst")?.child("custShow")?;
    let rels = q.relationships(&main);
    let parts: Vec<String> = x.child("sldIdLst")?.all_items("sldId").filter_map(|s| Some(rels.get(s.rel("id")?)?.target.clone())).collect();
    let folder = "ppt/slides";
    let new: Vec<String> = (1..=parts.len()).map(|k| format!("{folder}/slide{k}.xml")).collect();
    if parts.iter().zip(&new).all(|(a, b)| key(a) == *b) {
        return None;
    }
    let names: HashMap<String, &String> = parts.iter().map(|p| key(p)).zip(&new).collect();
    // What they lead to is said from their folder. And nobody else can have one of the names.
    let taken = |n: &String| q.exists(n) && !names.contains_key(n);
    if names.len() != parts.len() || parts.iter().any(|p| key(dir_of(p)) != folder) || new.iter().any(taken) {
        return None;
    }
    // Everything is read before anything is written: the names go round.
    let mut out: Vec<(String, Vec<u8>)> = vec![];
    for (old, n) in parts.iter().zip(&new) {
        out.push((n.clone(), q.part(old).ok()?));
        if q.exists(&rels_path(old)) {
            out.push((rels_path(n), q.part(&rels_path(old)).ok()?));
        }
    }
    let lists: Vec<String> = q.names().filter(|n| n.ends_with(".rels")).map(String::from).collect();
    let mine: HashSet<String> = parts.iter().map(|p| key(&rels_path(p))).collect();
    for n in lists.into_iter().filter(|n| !mine.contains(&key(n))) {
        out.push((n.clone(), q.part(&n).ok()?));
    }
    for (n, b) in out.iter_mut().filter(|x| x.0.ends_with(".rels")) {
        let from = dir_of(n).trim_end_matches("_rels").trim_end_matches('/').to_string();
        let mut t = Tree::read(b).ok()?;
        let mut any = false;
        for r in t.root.elems_mut().filter(|r| r.attr("TargetMode").as_deref() != Some("External")) {
            let Some(new) = r.attr("Target").and_then(|t| names.get(&key(&ooxml::resolve(&from, &t)))) else { continue };
            r.set_attr("Target", &relative(&from, new));
            any = true;
        }
        if any {
            *b = t.write();
        }
    }
    let types = "[Content_Types].xml";
    let mut t = Tree::read(&q.part(types).ok()?).ok()?;
    for r in t.root.elems_mut() {
        if let Some(new) = r.attr("PartName").and_then(|p| names.get(&key(&p))) {
            r.set_attr("PartName", &format!("/{new}"));
        }
    }
    out.push((types.into(), t.write()));
    for p in &parts {
        q.delete(p);
        q.delete(&rels_path(p));
    }
    for (n, b) in out {
        q.set(&n, b);
    }
    q.write_linked().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_of_a_custom_show_are_in_order() {
        let mut e = Editor::blank();
        for _ in 0..3 {
            e.new_slide(None, 0).unwrap();
        }
        let titles = |b: &[u8]| -> Vec<String> {
            let mut q = Package::from_bytes(b.to_vec()).unwrap();
            let main = q.primary().unwrap();
            let rels = q.relationships(&main);
            let x = q.xml(&main).unwrap();
            x.child("sldIdLst").unwrap().all_items("sldId").map(|s| rels[s.rel("id").unwrap()].target.clone()).collect()
        };
        e.delete_slide(1).unwrap();
        e.move_slide(2, 0).unwrap();
        // Without a custom show nothing is touched.
        assert_ne!(titles(&e.bytes().unwrap()), ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml", "ppt/slides/slide3.xml"]);
        let s = ShowSettings { custom: vec![CustomShow { name: "A".into(), slides: vec![2, 0] }], range: ShowRange::Custom(0), ..e.show_settings() };
        e.set_show_settings(&s).unwrap();
        let b = e.bytes().unwrap();
        assert_eq!(titles(&b), ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml", "ppt/slides/slide3.xml"]);
        testdir::package::check("slides in order", &b);
        let mut again = Editor::new(b.clone()).unwrap();
        assert_eq!(again.show_settings(), e.show_settings());
        assert_eq!(in_order(&Arc::new(b)), None);
        // What is open goes on as it was, and is saved again.
        e.new_slide(None, 0).unwrap();
        assert_eq!(titles(&e.bytes().unwrap()).len(), 4);
        assert_eq!(again.num(), 3);
        again.delete_slide(0).unwrap();
        assert_eq!(titles(&again.bytes().unwrap()), ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"]);
    }
}
