//! Fields that name the slide, the file and its author, with the types LibreOffice writes in
//! PPTX: `slidename`, `file3` (name with extension; `file`, `file1` and `file2` are the whole
//! path, the folder and the bare name) and `author`. PowerPoint shows the stored text of those.
use crate::{family, placeholder, Engine};
use ooxml::xml::Node;

/// The fields a footer can hold inside its text, as `&[title]`, and their type.
pub const TOKENS: [(&str, &str); 3] = [("title", "slidename"), ("file", "file3"), ("author", "author")];

pub fn is_name(kind: &str) -> bool {
    matches!(kind, "slidename" | "author" | "file" | "file1" | "file2" | "file3")
}

/// Whether a page name is one LibreOffice made up (`page3`).
pub(crate) fn automatic(name: &str) -> bool {
    name.trim().is_empty() || name.strip_prefix("page").is_some_and(|r| r.parse::<u32>().is_ok())
}

/// The part of a path a kind of file field shows.
pub(crate) fn of_file(path: &str, kind: &str) -> String {
    let cut = path.rfind(['/', '\\']).map_or(0, |k| k + 1);
    let (folder, name) = path.split_at(cut);
    match kind {
        "file" => path,
        "file1" => folder,
        "file2" => name.rsplit_once('.').map_or(name, |x| x.0),
        _ => name,
    }
    .into()
}

/// What a slide is called: its own name, or the text of its title.
fn title(x: &Node) -> Option<String> {
    if let Some(n) = x.child("cSld").and_then(|c| c.attr("name")).filter(|n| !automatic(n)) {
        return Some(n.trim().into());
    }
    let shapes = x.path(&["cSld", "spTree"]).into_iter().flat_map(|t| t.all_items("sp"));
    let t = shapes.filter(|s| placeholder(s).is_some_and(|p| family(p.0) == "title")).find_map(|s| s.child("txBody")).map(ooxml::chart::dml_text)?;
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    (!t.is_empty()).then_some(t)
}

impl Engine<'_> {
    /// What a naming field shows; `None` if only its stored text is known.
    pub(crate) fn name_field(&mut self, kind: &str, number: i64) -> Option<String> {
        if kind == "slidename" {
            let p = self.slide.as_ref().filter(|p| p.node.is("sld"))?;
            return Some(title(&p.node).unwrap_or_else(|| number.to_string()));
        }
        self.named = true;
        if kind == "author" {
            if self.q.author.is_none() {
                self.q.author = Some(ooxml::properties::read(self.q).author);
            }
            return self.q.author.clone().filter(|a| !a.trim().is_empty());
        }
        Some(of_file(self.q.path.as_deref()?, kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{BodyPos, Editor, Footer, TextField};
    use document::Fonts;

    #[test]
    fn parts_of_a_path() {
        let v = |k| of_file("/a b/c.d/Talk.v2.pptx", k);
        assert_eq!((v("file"), v("file1"), v("file2"), v("file3")), ("/a b/c.d/Talk.v2.pptx".into(), "/a b/c.d/".into(), "Talk.v2".into(), "Talk.v2.pptx".into()));
        assert_eq!((of_file("C:\\x\\y.odp", "file3"), of_file("", "file2"), of_file("ñ", "file1")), ("y.odp".into(), "".into(), "".into()));
        assert!(automatic("page12") && automatic(" ") && !automatic("page") && !automatic("Intro"));
    }

    fn drawn(e: &mut Editor, i: usize) -> String {
        let p = e.draw(i, &mut Fonts::default()).unwrap().0;
        let mut s = String::new();
        for c in &p.commands {
            if let render::Command::Text { text, .. } = c {
                s += text;
                s.push(' ');
            }
        }
        s
    }

    #[test]
    fn shown_and_kept_up_to_date() {
        let mut e = Editor::blank();
        e.set_path(Some("/x/Talk.pptx"));
        e.set_author("Ada");
        let id = e.insert_text_box(0, [100., 300., 600., 50.]).unwrap();
        for f in [TextField::Author, TextField::File, TextField::Title] {
            e.insert_field(0, id, 0, BodyPos::default(), BodyPos::default(), f, &[]).unwrap();
        }
        assert!(e.logical(0, 0, 0).contains("Talk.pptx"));
        let t = drawn(&mut e, 0);
        assert!(t.contains("Talk.pptx") && t.contains("Ada"), "{t}");
        let v = e.version(0);
        e.set_path(Some("/x/Talk.pptx"));
        assert_eq!(e.version(0), v, "the same name draws nothing again");
        e.set_path(Some("/x/Other.pptx"));
        assert_ne!(e.version(0), v);
        e.poner_nombre_pagina(0, "Welcome").unwrap();
        let t = drawn(&mut e, 0);
        assert!(t.contains("Other.pptx") && t.contains("Welcome"), "{t}");
        // And in a footer, among text.
        let f = Footer { text: Some("A &[title] in &[file], &[x]".into()), ..Default::default() };
        e.set_footer(&[0], &f, false).unwrap();
        assert_eq!(e.footer(0), f);
        let b = e.bytes().unwrap();
        let mut e = Editor::new(b).unwrap();
        assert_eq!(e.footer(0), f);
        assert!(drawn(&mut e, 0).contains("Welcome"));
    }
}
