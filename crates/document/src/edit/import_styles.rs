//! Styles brought from another document, already read as DOCX: the chosen ones, with the styles they are
//! based on and the lists they number with. A style of the same kind and name is the same style.
use super::*;
use super::doc_styles::interior_w;
use crate::styles;
use ooxml::theme::Theme;

/// A file with more styles only offers these.
const MAX_STYLES: usize = 5000;

/// The paragraph and character styles of another file.
pub struct ForeignStyles {
    /// With the prefix `w`, and only what belongs to it.
    styles: Vec<Elem>,
    /// `w:num` and `w:abstractNum`.
    lists: Vec<Elem>,
    defaults: [Option<Elem>; 2],
    pub list: Vec<ForeignStyle>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ForeignStyle {
    /// As it is shown.
    pub name: String,
    /// Made by the user: its name is shown as it is.
    pub own: bool,
    pub character: bool,
    /// The text of that file uses it.
    pub used: bool,
    /// As it is stored, and its identifier there.
    raw: String,
    id: String,
}

fn val(e: &Elem, n: &str) -> Option<String> {
    e.child(n).and_then(|x| x.attr("val"))
}
/// The same with the prefix `w`, without what is of other namespaces, the revisions and the theme, that is not brought.
fn clean(e: &Elem, pre: &str, theme: &Theme) -> Elem {
    let local = |n: &str| n.strip_prefix(pre).and_then(|n| n.strip_prefix(':')).map(String::from);
    let mut o = Elem::new(0, &format!("w:{}", e.local()));
    for (k, v) in e.attributes() {
        if let Some(k) = local(&k).filter(|k| !k.starts_with("rsid") && !k.to_ascii_lowercase().contains("theme")) {
            o.set_attr(&format!("w:{k}"), &v);
        }
    }
    // The gradient behind a paragraph is ours, and says all of its colours.
    if let Some(g) = e.attr("gradient").filter(|_| e.is("shd")).and_then(|g| ooxml::shade::Gradient::from_word(&g)) {
        o.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
        o.set_attr("ro:gradient", &g.word());
    }
    if e.attributes().iter().any(|a| a.0.contains("theme") || a.0.contains("Theme")) {
        let n = e.to_node();
        let hex = |c: Option<u32>| c.map(|c| format!("{c:06X}"));
        match e.local() {
            "rFonts" => {
                for (k, t) in [("ascii", "asciiTheme"), ("hAnsi", "hAnsiTheme"), ("eastAsia", "eastAsiaTheme"), ("cs", "cstheme")] {
                    if let Some(t) = n.attr(t) {
                        o.set_attr(&format!("w:{k}"), if t.starts_with("major") { &theme.major } else { &theme.minor });
                    }
                }
            }
            "shd" => {
                if let Some(c) = hex(styles::shadow(&n, theme)) {
                    o.set_attr("w:val", "clear");
                    o.set_attr("w:color", "auto");
                    o.set_attr("w:fill", &c);
                }
            }
            // The colour of `color` is in `val`; in lines and borders, in `color`.
            "color" => {
                if let Some(c) = hex(styles::color(&n, theme)) {
                    o.set_attr("w:val", &c);
                }
            }
            _ => {
                if let Some(c) = hex(n.attr("themeColor").and(styles::color(&n, theme))) {
                    o.set_attr("w:color", &c);
                }
            }
        }
    }
    for h in &e.children {
        match h {
            Child::E(x) if local(&x.name).is_some() && !x.local().ends_with("Change") && !matches!(x.local(), "ins" | "del" | "rsid" | "nsid" | "tmpl") => o.children.push(Child::E(clean(x, pre, theme))),
            Child::E(_) => {}
            h => o.children.push(h.clone()),
        }
    }
    o
}

impl ForeignStyles {
    pub fn read(mut q: Package) -> R<ForeignStyles> {
        let part = q.primary().map_err(err)?;
        let rels = q.relationships(&part);
        let theme = q.theme(&rels);
        let mut tree = |kind: &str| -> Option<Tree> {
            let r = rels.values().find(|r| r.kind == kind)?;
            Tree::read(&q.part(&r.target).ok()?).ok()
        };
        let s = tree("styles").ok_or("ese archivo no tiene estilos")?;
        let numbering = tree("numbering");
        let pre = s.root.prefix().to_string();
        if pre.is_empty() || !s.root.is("styles") {
            return Err("ese archivo usa una variante de formato que aquí no se lee".into());
        }
        let mut used = HashSet::new();
        if let Some(d) = q.part(&part).ok().and_then(|b| Tree::read(&b).ok()) {
            d.root.walk(&mut |x| {
                if matches!(x.local(), "pStyle" | "rStyle") {
                    used.extend(x.attr("val"));
                }
            });
        }
        let mut styles = vec![];
        let mut list = vec![];
        for x in s.root.elems().filter(|x| x.is("style")).take(MAX_STYLES) {
            let character = match x.attr("type").as_deref() {
                Some("paragraph") => false,
                Some("character") => true,
                _ => continue,
            };
            let default = matches!(x.attr("default").as_deref(), Some("1" | "true"));
            let (Some(id), Some(raw)) = (x.attr("styleId"), val(x, "name")) else { continue };
            // The one of text without a style says nothing.
            if character && default {
                continue;
            }
            let own = matches!(x.attr("customStyle").as_deref(), Some("1" | "true"));
            list.push(ForeignStyle { name: display_name(&raw, own), own, character, used: used.contains(&id) || default, raw, id });
            styles.push(clean(x, &pre, &theme));
        }
        if list.is_empty() {
            return Err("ese archivo no tiene estilos".into());
        }
        let lists = numbering.iter().flat_map(|t| t.root.elems().filter(|x| x.is("num") || x.is("abstractNum")).map(|x| clean(x, t.root.prefix(), &theme))).collect();
        let d = s.root.child("docDefaults");
        let default = |a: &str, b: &str| d.and_then(|d| d.child(a)?.child(b)).map(|x| clean(x, &pre, &theme));
        Ok(ForeignStyles { styles, lists, defaults: [default("pPrDefault", "pPr"), default("rPrDefault", "rPr")], list })
    }
    fn by_id(&self, id: &str) -> Option<usize> {
        self.list.iter().position(|s| s.id == id)
    }
    /// A list of that file, with new numbers: its `abstractNum` and its `num`.
    fn list_as(&self, num: &str, abs: i64, new: i64) -> Option<[Elem; 2]> {
        let find = |n: &str, k: &str, v: &str| self.lists.iter().find(|x| x.is(n) && x.attr(k).as_deref() == Some(v)).cloned();
        let mut n = find("num", "numId", num)?;
        let mut a = find("abstractNum", "abstractNumId", &val(&n, "abstractNumId")?)?;
        a.remove("styleLink");
        if a.child("numStyleLink").is_some() {
            return None;
        }
        a.set_attr("w:abstractNumId", &abs.to_string());
        n.set_attr("w:numId", &new.to_string());
        n.child_mut("abstractNumId")?.set_attr("w:val", &abs.to_string());
        Some([a, n])
    }
}

impl Editor {
    /// For each of the styles of another file, whether there is one here with its name.
    pub fn already_here(&mut self, f: &ForeignStyles) -> Vec<bool> {
        let Ok(i) = self.styles_part() else { return vec![false; f.list.len()] };
        f.list.iter().map(|s| self.same_style(i, s).is_some()).collect()
    }
    /// Identifier here of the style with that kind and name.
    fn same_style(&self, i: usize, s: &ForeignStyle) -> Option<String> {
        let kind = if s.character { "character" } else { "paragraph" };
        let x = self.others[i].tree.root.elems().find(|x| x.is("style") && x.attr("type").as_deref() == Some(kind) && val(x, "name").is_some_and(|n| n.eq_ignore_ascii_case(&s.raw)))?;
        x.attr("styleId")
    }
    /// Brings some styles of another file in one step; those already here change only if `replace`.
    /// Returns how many were brought, counting the ones they need.
    pub fn import_styles(&mut self, sel: Selection, f: &ForeignStyles, chosen: &[usize], replace: bool) -> R<(Selection, usize)> {
        let i = self.styles_part()?;
        // Which ones, and with what identifier each is known here.
        let mut ids: HashMap<usize, String> = HashMap::new();
        let mut bring: Vec<(usize, bool)> = vec![];
        let mut taken: HashSet<String> = HashSet::new();
        let mut stack: Vec<(usize, bool)> = chosen.iter().rev().filter(|k| **k < f.list.len()).map(|k| (*k, true)).collect();
        let asked: HashSet<usize> = chosen.iter().copied().collect();
        while let Some((k, _)) = stack.pop() {
            if ids.contains_key(&k) {
                continue;
            }
            let s = &f.list[k];
            match self.same_style(i, s) {
                Some(id) => {
                    ids.insert(k, id);
                    // One that is only needed by another stays as it is here.
                    if !replace || !asked.contains(&k) {
                        continue;
                    }
                    bring.push((k, true));
                }
                None => {
                    let mut id = if self.in_use(i, &s.id) { self.free_id(i, &s.raw) } else { s.id.clone() };
                    while !taken.insert(id.to_lowercase()) || self.in_use(i, &id) {
                        id.push('x');
                    }
                    ids.insert(k, id);
                    bring.push((k, false));
                }
            }
            for n in ["basedOn", "link"] {
                stack.extend(val(&f.styles[k], n).and_then(|b| f.by_id(&b)).map(|b| (b, false)));
            }
        }
        if bring.is_empty() {
            return Err("esos estilos ya están en el documento: marca Sustituir para cambiarlos".into());
        }
        // The lists they number with, once each.
        let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W}\"/>");
        let mut nums: HashMap<String, Option<i64>> = HashMap::new();
        let num_of = |k: usize| f.styles[k].child("pPr").and_then(|p| p.child("numPr")).and_then(|n| val(n, "numId")).filter(|n| n != "0");
        if bring.iter().any(|(k, _)| num_of(*k).is_some()) {
            let (part, mut a) = self.read_part("numbering", "numbering", &is_blank)?;
            let top = |a: &Tree, k: &str| a.root.elems().filter_map(|x| x.attr(k)?.parse::<i64>().ok()).max().unwrap_or(0).min(i32::MAX as i64);
            let (mut abs, mut num) = (top(&a, "abstractNumId"), top(&a, "numId"));
            for (k, _) in &bring {
                let Some(n) = num_of(*k).filter(|n| !nums.contains_key(n)) else { continue };
                let new = f.list_as(&n, abs + 1, num + 1);
                nums.insert(n, new.as_ref().map(|_| num + 1));
                let Some(v) = new else { continue };
                (abs, num) = (abs + 1, num + 1);
                for mut x in v {
                    // Each level belongs to its style, that may have another identifier here.
                    x.walk_mut(&mut |y| {
                        y.children.retain_mut(|h| match h {
                            Child::E(p) if p.is("pStyle") => match p.attr("val").and_then(|v| ids.get(&f.by_id(&v)?).cloned()) {
                                Some(id) => {
                                    p.set_attr("w:val", &id);
                                    true
                                }
                                None => false,
                            },
                            _ => true,
                        })
                    });
                    let mut s = String::new();
                    x.write(&mut s);
                    let pre = a.root.prefix().to_string();
                    let s = if pre == "w" { s } else { s.replace("<w:", &format!("<{pre}:")).replace("</w:", &format!("</{pre}:")).replace(" w:", &format!(" {pre}:")) };
                    let x = a.from_text(&s);
                    insert(&mut a.root, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
                }
            }
            say_ours(&mut a.root);
            self.q.set(&part, a.write());
        }
        let here = |n: &str, k: &str| {
            let d = self.others[i].tree.root.child("docDefaults");
            d.and_then(|d| d.child(n)?.child(k)).map(interior_w).unwrap_or_default()
        };
        let own = [here("pPrDefault", "pPr"), here("rPrDefault", "rPr")];
        let mut ready = vec![];
        for (k, over) in &bring {
            let mut x = f.styles[*k].clone();
            let id = &ids[k];
            x.set_attr("w:styleId", id);
            for n in ["basedOn", "next", "link"] {
                let Some(v) = val(&x, n) else { continue };
                match f.by_id(&v).and_then(|b| ids.get(&b)) {
                    Some(to) => x.child_mut(n).expect("just read").set_attr("w:val", to),
                    None => {
                        x.remove(n);
                    }
                }
            }
            if let Some(n) = num_of(*k) {
                let new = nums.get(&n).copied().flatten();
                if let Some(q) = x.child_mut("pPr") {
                    match (new, q.child_mut("numPr").and_then(|q| q.child_mut("numId"))) {
                        (Some(new), Some(e)) => e.set_attr("w:val", &new.to_string()),
                        _ => {
                            q.remove("numPr");
                        }
                    }
                }
            }
            // The first of a chain takes what its file gives to all, where this document gives something else.
            if x.child("basedOn").is_none() && !f.list[*k].character {
                for ((n, order), (d, mine)) in [("pPr", PPR_ORDER), ("rPr", R_ORDER)].into_iter().zip(f.defaults.iter().zip(&own)) {
                    let Some(d) = d else { continue };
                    if x.child(n).is_none() {
                        insert(&mut x, Elem::new(0, &format!("w:{n}")), super::doc_styles::STYLE_ORDER);
                    }
                    let Some(q) = x.child_mut(n) else { continue };
                    for y in d.elems().filter(|y| !y.is("lang")) {
                        let mut s = String::new();
                        y.write(&mut s);
                        if q.child(y.local()).is_none() && !mine.contains(&s) {
                            insert(q, y.clone(), order);
                        }
                    }
                }
            }
            if !over {
                x.remove_attr("default");
            }
            ready.push((x, id.clone(), *over));
        }
        let n = ready.len();
        let s = self.step(sel, false, |e| {
            for (mut x, id, over) in ready {
                let mut s = String::new();
                if !over {
                    x.write(&mut s);
                    e.insert_style(&s)?;
                    continue;
                }
                let (i, root, k, old) = e.style_elem(&id)?;
                // It goes on being, or not, the default one of this document.
                x.remove_attr("default");
                if let Some(d) = old.attr("default") {
                    x.set_attr("w:default", &d);
                }
                x.write(&mut s);
                let new = e.styles_xml(i, &s);
                e.subst(root, k, 1, vec![Child::E(new)]);
            }
            e.pending.all = true;
            Ok(sel)
        })?;
        Ok((s, n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_tests::editor_with;

    const STYLES: &str = r#"<x:styles xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="urn:w14"><x:docDefaults><x:rPrDefault><x:rPr><x:sz x:val="30"/><x:lang x:val="de-DE"/></x:rPr></x:rPrDefault></x:docDefaults>
        <x:style x:type="paragraph" x:default="1" x:styleId="Std"><x:name x:val="Normal"/></x:style>
        <x:style x:type="paragraph" x:styleId="Raiz"><x:name x:val="Raíz"/><x:rPr><x:b/><w14:glow w14:rad="1"/></x:rPr></x:style>
        <x:style x:type="paragraph" x:styleId="Hijo"><x:name x:val="Hijo"/><x:basedOn x:val="Raiz"/><x:next x:val="Perdido"/><x:pPr><x:numPr><x:numId x:val="7"/></x:numPr></x:pPr><x:rPr><x:color x:val="111111" x:themeColor="accent1"/></x:rPr></x:style>
        <x:style x:type="character" x:customStyle="1" x:styleId="Normal"><x:name x:val="Destacado"/><x:rPr><x:i/></x:rPr></x:style>
        <x:style x:type="table" x:styleId="T"><x:name x:val="Tabla"/></x:style></x:styles>"#;
    const NUMBERING: &str = r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="3"><w:nsid w:val="1"/><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:pStyle w:val="Hijo"/><w:lvlText w:val="%1)"/></w:lvl></w:abstractNum><w:num w:numId="7"><w:abstractNumId w:val="3"/></w:num></w:numbering>"#;

    fn other() -> ForeignStyles {
        let mut e = editor_with("<w:p><w:pPr><w:pStyle w:val=\"Hijo\"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>");
        // To have the part with its relationship.
        let _ = e.read_part("numbering", "numbering", NUMBERING).unwrap();
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        q.set("word/styles.xml", STYLES.into());
        q.set("word/numbering.xml", NUMBERING.into());
        ForeignStyles::read(Package::from_bytes(q.write().unwrap()).unwrap()).unwrap()
    }
    fn named(e: &mut Editor, n: &str) -> StyleInfo {
        e.list_styles().into_iter().find(|s| s.data.name == n && !s.id.starts_with('+')).unwrap()
    }

    #[test]
    fn brings_what_they_need() {
        let f = other();
        let names: Vec<_> = f.list.iter().map(|s| (s.name.as_str(), s.character, s.used)).collect();
        assert_eq!(names, [("Normal", false, true), ("Raíz", false, false), ("Hijo", false, true), ("Destacado", true, false)]);
        let mut e = editor_with("<w:p><w:r><w:t>uno</w:t></w:r></w:p>");
        assert_eq!(e.already_here(&f), [true, false, false, false]);
        let s = (e.start(), e.start());
        assert_eq!(e.import_styles(s, &f, &[2, 3], false).unwrap().1, 3);
        let (son, root, letters) = (named(&mut e, "Hijo"), named(&mut e, "Raíz"), named(&mut e, "Destacado"));
        assert_eq!(son.data.based, root.id);
        assert!(son.data.bold && son.data.size == 15. && son.data.next.is_empty());
        // The theme is not brought, so the colour is written out.
        assert_ne!(son.data.color, Some(0x111111));
        // Another style had its identifier.
        assert!(letters.character && letters.id != "Normal");
        e.paragraphs_with(s, &ParaFormat::Style(son.id)).unwrap();
        assert_eq!(e.paragraph(s.0.p).unwrap().mark.as_ref().map(|m| m.text.as_str()), Some("I)"));
        // Saved and read again it is the same, and nothing of other namespaces is left.
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/styles.xml").unwrap().to_vec()).unwrap();
        assert!(!x.contains("glow") && !x.contains("x:") && !x.contains("themeColor"));
        let mut again = Editor::from_package(q).unwrap();
        assert_eq!(named(&mut again, "Hijo").data, named(&mut e, "Hijo").data);
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert!(e.list_styles().iter().all(|s| s.data.name != "Hijo"));
    }

    #[test]
    fn replaces_only_if_asked() {
        let f = other();
        let mut e = editor_with("<w:p><w:r><w:t>uno</w:t></w:r></w:p>");
        let s = (e.start(), e.start());
        assert!(e.import_styles(s, &f, &[0], false).is_err());
        e.import_styles(s, &f, &[0], true).unwrap();
        let n = named(&mut e, "Normal");
        assert!(n.default && n.data.size == 15.);
        assert_eq!(e.paragraph(s.0.p).unwrap().chunks[0].prop.size, 15.);
        e.undo(false).unwrap();
        assert_eq!(e.paragraph(s.0.p).unwrap().chunks[0].prop.size, 11.);
        assert!(e.import_styles(s, &f, &[99], true).is_err());
    }
    #[test]
    fn the_gradient_of_a_style_comes_with_it() {
        let mut from = editor_with("<w:p><w:pPr><w:pStyle w:val=\"G\"/></w:pPr><w:r><w:t>uno</w:t></w:r></w:p>");
        let mut q = Package::from_bytes(from.bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/styles.xml").unwrap()).unwrap();
        let style = format!("<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"G\"><w:name w:val=\"Shaded\"/><w:pPr><w:shd xmlns:ro=\"{}\" w:val=\"clear\" w:color=\"auto\" w:fill=\"800080\" ro:gradient=\"linear 90 0:FF0000 1:0000FF\"/></w:pPr></w:style></w:styles>", ooxml::chart::ODF_URI);
        q.set("word/styles.xml", x.replace("</w:styles>", &style).into_bytes());
        let f = ForeignStyles::read(q).unwrap();
        let k = f.list.iter().position(|s| s.name == "Shaded").unwrap();
        let mut e = editor_with("<w:p><w:r><w:t>uno</w:t></w:r></w:p>");
        let s = (e.start(), e.start());
        e.import_styles(s, &f, &[k], false).unwrap();
        let id = named(&mut e, "Shaded").id;
        e.paragraphs_with(s, &ParaFormat::Style(id)).unwrap();
        let b = e.bytes().unwrap();
        testdir::package::check("a style with a gradient", &b);
        for e in [e, Editor::new(b).unwrap()] {
            assert_eq!(e.paragraph(e.start().p).unwrap().prop.gradient.as_ref().map(|g| g.word()).as_deref(), Some("linear 90 0:FF0000 1:0000FF"));
        }
    }
}
