//! Diagrams of `ooxml::diagram` in a text: put in the line, and changed where they are.
use super::objects::{figure, frame, frame_mut};
use super::*;
use ooxml::diagram::{read, Diagram, Drawn, Place};

/// With its namespaces, that the document may call something else.
const OPEN: &str = "<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\">";

impl Editor {
    /// The diagram a group was made as, with the texts it has now.
    pub fn diagram(&self, id: u32) -> Option<Diagram> {
        read(self.root(id).find(id).filter(|e| e.is("drawing")).and_then(frame).and_then(figure).filter(|f| f.is("wgp"))?)
    }
    /// The groups there are, that may have been made as diagrams.
    pub fn drawn_groups(&self) -> Vec<u32> {
        let mut v = vec![];
        let mut look = |x: &Elem| if x.is("drawing") && frame(x).and_then(figure).is_some_and(|f| f.is("wgp")) { v.push(x.id) };
        self.tree.root.walk(&mut look);
        self.others.iter().for_each(|o| o.tree.root.walk(&mut look));
        v
    }
    /// Room for a new one at the cursor, in points.
    pub fn diagram_room(&self, sel: Selection) -> (f32, f32) {
        let w = self.text_width(sel.1.p).max(72.);
        (w, (w * 0.55).min(self.doc.sections.get(self.section_of(sel.1.p)).map_or(600., |s| (s.height - s.margin[0] - s.margin[2] - 30.).max(72.))))
    }
    /// Puts a diagram, laid out in a box of `size` points, at the cursor or in the place of the one of `old`.
    pub fn put_diagram(&mut self, sel: Selection, old: Option<u32>, d: &Diagram, drawn: &Drawn, size: (f32, f32)) -> R<Selection> {
        d.check()?;
        if drawn.letter() == 0. {
            return Err("los textos no caben en el diagrama".into());
        }
        let theme = self.theme();
        let n = self.max_docpr() + 1;
        // The first number is for the drawing itself.
        // In a document without a theme, colours by the name they have in it would be drawn black.
        let bare = !self.part_of("theme").is_some_and(|p| self.q.exists(&p));
        let graphic = drawn.xml(Place::Text, (0., 0.), n + 1, "", &theme, bare).0;
        let said = d.said();
        let Some(id) = old else {
            let emu = |v: f32| (v as f64 * 12_700.).round() as i64;
            let size = (emu(size.0), emu(size.1));
            let name = ooxml::numbered(d.kind.title(), n);
            return self.as_one(|e| {
                // It is as wide as the page: in a paragraph of its own.
                let mut sel = sel;
                if sel.0 == sel.1 && e.len(sel.1.p) > 0 {
                    let (starts, ends) = (sel.1.i == 0, sel.1.i == e.len(sel.1.p));
                    if !starts {
                        sel = e.split(sel)?;
                    }
                    if !ends {
                        let p = sel.1.p;
                        let below = e.split(sel)?;
                        // The one that is left empty above.
                        sel = if e.exists(TextPos { p, i: 0 }) && below.1.p != p { (TextPos { p, i: 0 }, TextPos { p, i: 0 }) } else { below };
                    }
                }
                e.insert_graphic(sel, &NewGraphic { graphic: &graphic, name: &name, description: Some(&said), size, pictures: vec![], charts: vec![], names: "" })
            });
        };
        self.with_drawing(sel, id, |e, x| {
            let f = frame_mut(x).ok_or("ese objeto no se puede cambiar aquí")?;
            let new = e.xml(&graphic.replacen("<a:graphic>", OPEN, 1));
            *f.child_mut("graphic").ok_or("ese objeto no se puede cambiar aquí")? = new;
            if let Some(p) = f.child_mut("docPr") {
                p.set_attr("descr", &said);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::diagram::{from_lines, Kind};

    fn width(s: &str, _: bool) -> f32 {
        s.chars().count() as f32 * 0.5
    }
    #[test]
    fn in_a_text_and_changed_there() {
        for kind in Kind::ALL {
            let mut e = Editor::blank();
            let s = (e.start(), e.start());
            let d = Diagram { kind, items: from_lines("Plan & do\n    Think\nCheck\nMend") };
            let size = (451., 240.);
            let s = e.put_diagram(s, None, &d, &d.lay_out(size, 14., &mut width), size).unwrap();
            let b = e.bytes().unwrap();
            testdir::package::check("a diagram in a text", &b);
            let mut r = Editor::new(b).unwrap();
            let id = drawings(&r)[0];
            assert_eq!(r.diagram(id).as_ref(), Some(&d));
            assert!(r.alt_text(id).is_some_and(|t| t.starts_with("Plan & do; Think")), "{:?}", r.alt_text(id));
            let more = Diagram { kind: Kind::Process, items: from_lines("One\nTwo") };
            let at = (r.start(), r.start());
            r.put_diagram(at, Some(id), &more, &more.lay_out(size, 14., &mut width), size).unwrap();
            assert_eq!(drawings(&r).len(), 1);
            assert_eq!(r.diagram(drawings(&r)[0]), Some(more));
            testdir::package::check("a diagram changed in a text", &r.bytes().unwrap());
            r.undo(false);
            assert_eq!(r.diagram(drawings(&r)[0]), Some(d));
            assert!(e.exists(s.0));
            e.undo(false);
            assert!(drawings(&e).is_empty());
        }
    }
    #[test]
    fn in_a_document_without_a_theme() {
        let mut q = crate::blank::template();
        let d = Diagram { kind: Kind::Hierarchy, items: from_lines("Boss\n    One\n    Two") };
        for bare in [false, true] {
            if bare {
                q.delete("word/theme/theme1.xml");
            }
            let mut e = Editor::new(q.write().unwrap()).unwrap();
            let s = (e.start(), e.start());
            let size = e.diagram_room(s);
            e.put_diagram(s, None, &d, &d.lay_out(size, 14., &mut width), size).unwrap();
            let x = String::from_utf8(ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/document.xml").unwrap()).unwrap();
            assert!(x.contains("schemeClr") != bare && x.contains("themeColor") != bare && x.contains("asciiTheme") != bare && x.contains("srgbClr val=\"4472C4\"") == bare, "{x}");
            assert_eq!(e.diagram(drawings(&e)[0]).as_ref(), Some(&d));
        }
    }
    #[test]
    fn in_a_paragraph_of_its_own() {
        for at in [0, 4, 9] {
            let mut e = Editor::blank();
            let s = e.start();
            e.write((s, s), "One, two.", &[]).unwrap();
            let before = e.bytes().unwrap();
            let z = TextPos { p: s.p, i: at };
            let d = Diagram { kind: Kind::List, items: from_lines("A\nB") };
            let size = e.diagram_room((z, z));
            e.put_diagram((z, z), None, &d, &d.lay_out(size, 14., &mut width), size).unwrap();
            let v: Vec<(String, bool)> = e.doc.sections[0].blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some((p.text(), {
                let mut drawn = false;
                if let Some(x) = e.tree.root.find(p.id) {
                    x.walk(&mut |x| drawn |= x.is("drawing"));
                }
                drawn
            })) } else { None }).collect();
            let alone = v.iter().position(|p| p.1).unwrap();
            assert!(v[alone].0.trim_matches('\u{fffc}').is_empty(), "{at}: {v:?}");
            assert_eq!(v.len(), if at == 4 { 3 } else { 2 }, "{at}: {v:?}");
            assert_eq!(alone, (at > 0) as usize, "{at}: {v:?}");
            e.undo(false);
            assert!(e.bytes().unwrap() == before, "{at}: one step");
        }
    }
    fn drawings(e: &Editor) -> Vec<u32> {
        let mut v = vec![];
        e.tree.root.walk(&mut |x| if x.is("drawing") { v.push(x.id) });
        v
    }
}
