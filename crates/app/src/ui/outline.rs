//! Headings and bookmarks of a text document with their page, for the PDF outline and internal links.
use render::Fonts;
use layout::Page;
use ooxml::xml::Node;
use std::collections::HashMap;

/// A heading and where it sits in the pages.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub title: String,
    /// 1 is the level of the main headings.
    pub level: u8,
    pub page: usize,
    pub y: f32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub titles: Vec<Anchor>,
    /// `#name` of each bookmark: page and height.
    pub targets: HashMap<String, (usize, f32)>,
}

/// Level from the style id, for styles without a known name: Heading1, Título2, Titre3…
fn level_of_id(id: &str) -> Option<u8> {
    let l = id.to_lowercase();
    let n = l.trim_start_matches(|c: char| !c.is_ascii_digit());
    let base = &l[..l.len() - n.len()];
    let base: String = base.chars().filter(|c| c.is_alphabetic()).collect();
    let d: u8 = n.parse().ok()?;
    (["heading", "ttulo", "titulo", "título", "titre", "berschrift", "überschrift", "titolo", "kop"].contains(&base.as_str()) && (1..=9).contains(&d)).then_some(d)
}

/// Outline level of each paragraph style: from its name ("heading 2") or its `outlineLvl`, inherited.
pub fn levels(styles: Option<&Node>) -> HashMap<String, u8> {
    let mut own: HashMap<&str, (Option<u8>, Option<&str>)> = HashMap::new();
    for s in styles.iter().flat_map(|e| e.all_items("style")).filter(|s| s.attr("type") == Some("paragraph")) {
        let Some(id) = s.attr("styleId") else { continue };
        let name = s.child("name").and_then(|n| n.attr("val")).unwrap_or("").to_lowercase();
        let by_name = name.strip_prefix("heading ").and_then(|d| d.trim().parse::<u8>().ok()).filter(|d| (1..=9).contains(d));
        let outline = s.path(&["pPr", "outlineLvl"]).and_then(|o| o.num::<u8>("val")).map(|v| if v < 9 { v + 1 } else { 0 });
        let based = s.child("basedOn").and_then(|b| b.attr("val"));
        own.insert(id, (by_name.or(outline), based));
    }
    let mut v = HashMap::new();
    for id in own.keys() {
        // Walk up the base styles, without looping.
        let (mut a, mut n) = (Some(*id), None);
        for _ in 0..20 {
            let Some((level, base)) = a.and_then(|x| own.get(x)) else { break };
            if level.is_some() {
                n = *level;
                break;
            }
            a = *base;
        }
        if let Some(n) = n.or_else(|| level_of_id(id)).filter(|n| *n > 0) {
            v.insert(id.to_string(), n);
        }
    }
    v
}

/// Paragraphs that are headings (id and level) and bookmarks with their paragraph.
fn from_xml(body: &Node, levels: &HashMap<String, u8>) -> (Vec<(u32, u8)>, Vec<(String, u32)>) {
    let (mut titles, mut marks) = (vec![], vec![]);
    // Bookmarks outside a paragraph belong to the next one.
    let mut loose: Vec<String> = vec![];
    fn walk<'a>(n: &'a Node, f: &mut dyn FnMut(&'a Node), depth: usize) {
        for h in &n.children {
            f(h);
            if !h.is("p") && depth < 64 {
                walk(h, f, depth + 1);
            }
        }
    }
    walk(
        body,
        &mut |x| {
            if x.is("bookmarkStart") {
                loose.extend(x.attr("name").map(String::from));
                return;
            }
            if !x.is("p") || x.id == 0 {
                return;
            }
            let ppr = x.child("pPr");
            let direct = ppr.and_then(|p| p.child("outlineLvl")).and_then(|o| o.num::<u8>("val")).filter(|v| *v < 9).map(|v| v + 1);
            let style = ppr.and_then(|p| p.child("pStyle")).and_then(|s| s.attr("val"));
            if let Some(n) = direct.or_else(|| levels.get(style?).copied()) {
                titles.push((x.id, n));
            }
            let mut inside = std::mem::take(&mut loose);
            x.walk(&mut |b| {
                if b.is("bookmarkStart") {
                    inside.extend(b.attr("name").map(String::from));
                }
            });
            marks.extend(inside.into_iter().take(1000).map(|m| (m, x.id)));
        },
        0,
    );
    (titles, marks)
}

/// Places each heading and bookmark on its page, with the text shown.
pub fn lookup(page_list: &[Page], titles: &[(u32, u8)], marks: &[(String, u32)]) -> Outline {
    let mut want: HashMap<u32, Option<(usize, f32, String)>> = titles.iter().map(|t| (t.0, None)).chain(marks.iter().map(|m| (m.1, None))).collect();
    for (i, p) in page_list.iter().enumerate() {
        for t in &p.texts {
            let Some(e) = want.get_mut(&t.source.p) else { continue };
            let (page_idx, _, s) = e.get_or_insert_with(|| (i, t.y, String::new()));
            if *page_idx == i && s.len() < 300 {
                s.push_str(&t.shape.text);
                if t.following != layout::After::Nothing {
                    s.push(' ');
                }
            }
        }
    }
    let position = |id: &u32| want.get(id).and_then(|x| x.as_ref());
    let titles = titles
        .iter()
        .filter_map(|(id, level)| {
            let (page, y, s) = position(id)?;
            let title = s.split_whitespace().collect::<Vec<_>>().join(" ");
            (!title.is_empty()).then(|| Anchor { title: title.chars().take(200).collect(), level: *level, page: *page, y: (y - 6.).max(0.) })
        })
        .collect();
    let targets = marks.iter().filter_map(|(m, id)| position(id).map(|(p, y, _)| (format!("#{m}"), (*p, (y - 6.).max(0.))))).collect();
    Outline { titles, targets }
}

/// Reads an unedited document and lays it out with ids, as when editing starts.
/// The pages match the ones shown, so we know where each paragraph lands.
pub fn from_file(b: Vec<u8>) -> Result<Outline, String> {
    let mut q = ooxml::Package::from_bytes(b.clone()).map_err(|e| e.to_string())?;
    let part = q.primary().map_err(|e| e.to_string())?;
    let tree = ooxml::tree::Tree::read(&q.part(&part).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let rels = q.relationships(&part);
    let styles = rels.values().find(|r| r.kind == "styles").and_then(|r| q.xml(&r.target).ok());
    let node = tree.root.to_node();
    let body = node.child("body").ok_or("no es un documento de texto")?;
    let (titles, marks) = from_xml(body, &levels(styles.as_ref()));
    if titles.is_empty() && marks.is_empty() {
        return Ok(Outline::default());
    }
    let ed = document::edit::Editor::new(b)?;
    let (page_list, _) = layout::layout_editable(&ed.doc, &mut Fonts::default());
    Ok(lookup(&page_list, &titles, &marks))
}

/// Style levels of a file on disk, or none.
pub fn levels_of(path: &std::path::Path) -> HashMap<String, u8> {
    let Ok(mut q) = ooxml::Package::open(path) else { return HashMap::new() };
    let Ok(part) = q.primary() else { return HashMap::new() };
    let rels = q.relationships(&part);
    let e = rels.values().find(|r| r.kind == "styles").and_then(|r| q.xml(&r.target).ok());
    levels(e.as_ref())
}

/// Headings of a document being edited: its paragraphs (id and style) already carry ids that match the pages.
pub fn from_edited(paragraphs: &[(u32, String)], path: Option<&std::path::Path>, page_list: &[Page]) -> Outline {
    let n = path.map(levels_of).unwrap_or_default();
    let t: Vec<(u32, u8)> = paragraphs.iter().filter_map(|(id, e)| Some((*id, n.get(e).copied().or_else(|| level_of_id(e))?))).collect();
    lookup(page_list, &t, &[])
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn levels_by_name_outline_inheritance_and_id() {
        let x = Node::read(
            br#"<w:styles xmlns:w="w"><w:style w:type="paragraph" w:styleId="Ttulo1"><w:name w:val="heading 1"/></w:style>
            <w:style w:type="paragraph" w:styleId="Mio"><w:name w:val="Mine"/><w:pPr><w:outlineLvl w:val="2"/></w:pPr></w:style>
            <w:style w:type="paragraph" w:styleId="Hijo"><w:name w:val="Hijo"/><w:basedOn w:val="Mio"/></w:style>
            <w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="Raro"/></w:style>
            <w:style w:type="paragraph" w:styleId="Cuerpo"><w:name w:val="Body"/><w:pPr><w:outlineLvl w:val="9"/></w:pPr></w:style>
            <w:style w:type="paragraph" w:styleId="Bucle"><w:basedOn w:val="Bucle"/></w:style></w:styles>"#,
        )
        .unwrap();
        let n = levels(Some(&x));
        let mut v: Vec<_> = n.into_iter().collect();
        v.sort_unstable();
        assert_eq!(v, [("Heading4".into(), 4), ("Hijo".into(), 3), ("Mio".into(), 3), ("Ttulo1".into(), 1)]);
        assert_eq!([level_of_id("Título2"), level_of_id("berschrift3"), level_of_id("Normal"), level_of_id("Heading0")], [Some(2), Some(3), None, None]);
    }

    /// Minimal Word document: a heading with a bookmark, others without, and a page break.
    pub fn docx() -> Vec<u8> {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let doc = format!(
            r#"<w:document xmlns:w="{w}"><w:body><w:p><w:r><w:t>Portada</w:t></w:r><w:hyperlink w:anchor="_Toc1"><w:r><w:t> ver</w:t></w:r></w:hyperlink></w:p>
            <w:bookmarkStart w:id="1" w:name="_Toc1"/><w:p><w:pPr><w:pStyle w:val="T1"/><w:pageBreakBefore/></w:pPr><w:r><w:t>Primero</w:t></w:r></w:p><w:bookmarkEnd w:id="1"/>
            <w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>Directo</w:t></w:r><w:bookmarkStart w:id="2" w:name="aqui"/></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:pPr><w:pStyle w:val="T1"/></w:pPr><w:r><w:t>En tabla</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr/></w:body></w:document>"#
        );
        let styles = format!(r#"<w:styles xmlns:w="{w}"><w:style w:type="paragraph" w:styleId="T1"><w:name w:val="heading 1"/></w:style></w:styles>"#);
        let rels = |v: &[(&str, &str)]| {
            let s: String = v.iter().enumerate().map(|(i, (t, d))| format!(r#"<Relationship Id="r{i}" Type="{r}/{t}" Target="{d}"/>"#)).collect();
            format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{s}</Relationships>"#)
        };
        let mut q = ooxml::Package::new(&[
            ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#),
            ("_rels/.rels", &rels(&[("officeDocument", "word/document.xml")])),
            ("word/document.xml", &doc),
            ("word/_rels/document.xml.rels", &rels(&[("styles", "styles.xml")])),
            ("word/styles.xml", &styles),
        ]);
        q.write().unwrap()
    }

    #[test]
    fn headings_and_bookmarks_on_their_page() {
        let e = from_file(docx()).unwrap();
        let t: Vec<_> = e.titles.iter().map(|a| (a.title.as_str(), a.level, a.page)).collect();
        assert_eq!(t, [("Primero", 1, 1), ("Directo", 2, 1), ("En tabla", 1, 1)]);
        assert!(e.titles[0].y < e.titles[1].y);
        assert_eq!(e.targets.len(), 2);
        assert_eq!(e.targets["#_Toc1"], (1, e.titles[0].y));
        assert_eq!(e.targets["#aqui"].0, 1);
        assert!(from_file(b"no es un zip".to_vec()).is_err());
    }
}
