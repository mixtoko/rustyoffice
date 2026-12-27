//! Changes to the notes master: the size of the slide, the letters of the notes, and the header,
//! footer, date and number of its pages. The rest of the master stays as it was.
use super::*;
use crate::{notes_page, Edges};

const ORDER: [&str; 6] = ["cSld", "clrMap", "hf", "notesStyle", "extLst", ""];

impl Editor {
    fn notes_master_part(&mut self) -> Option<String> {
        self.pres_links().all.values().find(|r| r.kind == "notesMaster" && !r.external).map(|r| r.target.clone())
    }
    /// The notes master as it is now, or a new one.
    fn notes_master_tree(&mut self) -> Arc<Tree> {
        if let Some(t) = &self.state.notes_master {
            return t.clone();
        }
        let own = self.notes_master_part().and_then(|p| self.q.part(&p).ok()).and_then(|b| Tree::read(&b).ok());
        Arc::new(own.unwrap_or_else(|| Tree::read(template::notes_master().as_bytes()).expect("own notes master")))
    }
    /// The master of the handouts as it is now, if there is one.
    fn handout_master_tree(&mut self) -> Option<Arc<Tree>> {
        if let Some(t) = &self.state.handout_master {
            return Some(t.clone());
        }
        let part = self.pres_links().all.values().find(|r| r.kind == "handoutMaster" && !r.external).map(|r| r.target.clone())?;
        Tree::read(&self.q.part(&part).ok()?).ok().map(Arc::new)
    }
    pub fn notes_page(&mut self) -> NotesPage {
        let same = |a: &Option<Arc<Tree>>, b: &Option<Arc<Tree>>| match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if let Some((_, x)) = self.notes_look.as_ref().filter(|(t, _)| same(&t[0], &self.state.notes_master) && same(&t[1], &self.state.handout_master)) {
            return NotesPage { first: self.first_number(), ..x.clone() };
        }
        let x = self.read_notes_page();
        self.notes_look = Some(([self.state.notes_master.clone(), self.state.handout_master.clone()], x.clone()));
        NotesPage { first: self.first_number(), ..x }
    }
    fn read_notes_page(&mut self) -> NotesPage {
        let size = self.pres.root.child("notesSz").map(|s| s.to_node()).map(|s| (crate::emu(&s, "cx"), crate::emu(&s, "cy")));
        let handout = self.handout_master_tree().map(|t| t.root.to_node());
        notes_page::read(&self.notes_master_tree().root.to_node(), size).with_handout(handout.as_ref())
    }
    pub fn set_notes_page(&mut self, x: &NotesPage) -> R<()> {
        let now = self.notes_page();
        if now == *x {
            return Ok(());
        }
        let mut t = self.notes_master_tree();
        let a = Arc::make_mut(&mut t);
        let pa = prefix(&mut a.root, A, "a");
        let pp = a.root.prefix().to_string();
        let xfrm = |b: [f32; 4]| place_xml(&pa, b);
        let kind_of = |e: &Elem| placeholder_of(e).map(|m| m.0);
        // Where the slide and the notes go.
        for (kind, before, b) in [("sldImg", now.slide, x.slide), ("body", now.body, x.body)] {
            if before == b {
                continue;
            }
            let new = a.from_text(&xfrm(b));
            let shape = tree_mut(&mut a.root).and_then(|t| t.elems_mut().find(|e| kind_of(e).as_deref() == Some(kind)));
            if let Some(p) = shape.and_then(|s| s.child_mut("spPr")) {
                p.remove("xfrm");
                insert(p, new, SPPR_ORDER);
            }
        }
        write_edges(a, x.size, &now.edges(), &x.edges())?;
        // The letters.
        if (now.letters, &now.font) != (x.letters, &x.font) {
            if a.root.child("notesStyle").is_none() {
                let s = a.new(&format!("{pp}:notesStyle"));
                insert(&mut a.root, s, &ORDER);
            }
            let mut s = a.root.child("notesStyle").cloned().expect("notesStyle");
            if s.child("lvl1pPr").is_none() {
                let l = a.new(&format!("{pa}:lvl1pPr"));
                s.children.insert(0, Child::E(l));
            }
            for l in s.elems_mut().filter(|e| e.local().starts_with("lvl")) {
                if l.child("defRPr").is_none() {
                    let d = a.new(&format!("{pa}:defRPr"));
                    l.children.push(Child::E(d));
                }
                let d = l.child_mut("defRPr").expect("defRPr");
                text_edit::apply(a, d, &TextFormat::Size(x.letters.clamp(4., 96.)), &pa);
                match &x.font {
                    Some(f) => text_edit::apply(a, d, &TextFormat::Font(f.clone()), &pa),
                    None => _ = d.remove("latin"),
                }
            }
            a.root.remove("notesStyle");
            insert(&mut a.root, s, &ORDER);
        }
        // The handouts, only if there is a master for them or they are to be different.
        let own = x.handout.as_deref().cloned().unwrap_or_else(|| x.edges());
        let mut handout = match self.handout_master_tree() {
            None if x.handout.is_some() => Some(Arc::new(Tree::read(template::handout_master().as_bytes()).expect("own handout master"))),
            h => h.filter(|h| notes_page::read(&h.root.to_node(), None).edges() != own),
        };
        if let Some(h) = &mut handout {
            let was = notes_page::read(&h.root.to_node(), None).edges();
            write_edges(Arc::make_mut(h), x.size, &was, &own)?;
        }
        let notes = NotesPage { handout: None, ..now } != NotesPage { handout: None, ..x.clone() };
        self.make(None, |e| {
            if notes {
                e.state.notes_master = Some(t);
            }
            if handout.is_some() {
                e.state.handout_master = handout;
            }
            Ok(())
        })
    }
}
/// Header, footer, date and number of the master of a page of that size: their places, in the corners.
fn write_edges(a: &mut Tree, (w, h): (f32, f32), now: &Edges, x: &Edges) -> R<()> {
    let lang = crate::text_language();
    let pa = prefix(&mut a.root, A, "a");
    let pp = a.root.prefix().to_string();
    let xfrm = |b: [f32; 4]| place_xml(&pa, b);
    let kind_of = |e: &Elem| placeholder_of(e).map(|m| m.0);
    let (cw, ch) = (w * 0.433, h * 0.05);
    let places = [("hdr", !x.header.is_empty(), [0., 0., cw, ch], "l"), ("dt", x.date.is_some(), [w - cw, 0., cw, ch], "r"), ("ftr", !x.footer.is_empty(), [0., h - ch, cw, ch], "l"), ("sldNum", x.number, [w - cw, h - ch, cw, ch], "r")];
    let mut flags = vec![];
    for (kind, on, place, side) in places {
        flags.push((kind, on));
        let text = match kind {
            "hdr" => &x.header,
            "ftr" => &x.footer,
            _ => "",
        };
        let has = tree_of(&a.root).and_then(|t| t.elems().find(|e| kind_of(e).as_deref() == Some(kind))).map(|e| e.id);
        if !on {
            // A text that is no longer wanted; the others only stop being shown.
            if let (Some(id), "hdr" | "ftr") = (has, kind) {
                if let Some(t) = tree_mut(&mut a.root) {
                    t.children.retain(|c| !matches!(c, Child::E(e) if e.id == id));
                }
            }
            continue;
        }
        let run = |s: &str| format!("<{pa}:r><{pa}:rPr lang=\"{lang}\"/><{pa}:t>{}</{pa}:t></{pa}:r>", ooxml::tree::escape(s));
        let field = |id: &str, kind: &str, t: &str| format!("<{pa}:fld id=\"{{{id}}}\" type=\"{kind}\"><{pa}:rPr lang=\"{lang}\"/><{pa}:t>{t}</{pa}:t></{pa}:fld>");
        let body = match kind {
            "dt" => match &x.date {
                Some(FooterDate::Fixed(s)) => run(s),
                Some(FooterDate::Auto(k)) => field("1D8BD707-D9CF-40AE-B4C6-C98DA3205C09", &format!("datetime{}", k.clamp(&1, &13)), &ooxml::tree::escape(&date_shown(*k))),
                None => String::new(),
            },
            "sldNum" => field("B6F15528-21DE-4FAA-801E-634DDDAF4B2B", "slidenum", "‹#›"),
            _ => run(text),
        };
        let paragraph = format!("<{pa}:p>{body}</{pa}:p>");
        match has {
            Some(id) if kind == "hdr" && now.header != x.header || kind == "ftr" && now.footer != x.footer || kind == "dt" && now.date != x.date => {
                let mut p = a.from_text(&paragraph);
                // With the look its letters and its paragraph had.
                let was = a.root.find(id).and_then(|e| e.child("txBody")?.child("p").cloned());
                if let Some(was) = was {
                    let run = |e: &Elem| e.is("r") || e.is("fld");
                    if let (Some(look), Some(new)) = (was.elems().find(|e| run(e)).and_then(|r| r.child("rPr").cloned()), p.elems_mut().find(|e| run(e))) {
                        new.remove("rPr");
                        new.children.insert(0, Child::E(look));
                    }
                    if let Some(pp) = was.child("pPr").cloned() {
                        p.children.insert(0, Child::E(pp));
                    }
                }
                if let Some(b) = a.root.find_mut(id).and_then(|e| e.child_mut("txBody")) {
                    b.children.retain(|c| !matches!(c, Child::E(e) if e.is("p")));
                    b.children.push(Child::E(p));
                }
            }
            Some(_) => {}
            None => {
                let n = next_cnv(&a.root);
                let s = a.from_text(&format!("<{pp}:sp><{pp}:nvSpPr><{pp}:cNvPr id=\"{n}\" name=\"{kind} {n}\"/><{pp}:cNvSpPr><{pa}:spLocks noGrp=\"1\"/></{pp}:cNvSpPr><{pp}:nvPr><{pp}:ph type=\"{kind}\" sz=\"quarter\"/></{pp}:nvPr></{pp}:nvSpPr><{pp}:spPr>{}<{pa}:prstGeom prst=\"rect\"><{pa}:avLst/></{pa}:prstGeom></{pp}:spPr><{pp}:txBody><{pa}:bodyPr/><{pa}:lstStyle><{pa}:lvl1pPr algn=\"{side}\"><{pa}:defRPr sz=\"1200\"/></{pa}:lvl1pPr></{pa}:lstStyle>{paragraph}</{pp}:txBody></{pp}:sp>", xfrm(place)));
                tree_mut(&mut a.root).ok_or("el patrón de notas está dañado")?.children.push(Child::E(s));
            }
        }
    }
    let mut hf = a.root.child("hf").cloned().unwrap_or_else(|| a.new(&format!("{pp}:hf")));
    for (k, on) in flags {
        match on {
            true => hf.remove_attr(k),
            false => hf.set_attr(k, "0"),
        }
    }
    a.root.remove("hf");
    insert(&mut a.root, hf, &ORDER);
    Ok(())
}
fn place_xml(pa: &str, b: [f32; 4]) -> String {
    format!("<{pa}:xfrm><{pa}:off x=\"{}\" y=\"{}\"/><{pa}:ext cx=\"{}\" cy=\"{}\"/></{pa}:xfrm>", emu(b[0]), emu(b[1]), emu(b[2]), emu(b[3]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notes_master_changed_and_saved() {
        let mut e = Editor::blank();
        let before = e.notes_page();
        assert_eq!((before.letters, before.number, before.header.as_str()), (12., false, ""));
        let mut x = before.clone();
        (x.letters, x.header, x.footer, x.number, x.date) = (18., "Course <1>".into(), "Foot".into(), true, Some(FooterDate::Auto(4)));
        x.slide = [100., 80., 340., 191.];
        x.font = Some("Georgia".into());
        e.set_notes_page(&x).unwrap();
        let same = |a: &NotesPage, b: &NotesPage| {
            assert!(a.slide.iter().zip(&b.slide).all(|(p, q)| (p - q).abs() < 0.1));
            assert_eq!((a.letters, &a.font, &a.header, &a.footer, a.number, &a.date), (b.letters, &b.font, &b.header, &b.footer, b.number, &b.date));
        };
        same(&e.notes_page(), &x);
        e.set_notes(0, "note").unwrap();
        let b = e.bytes().unwrap();
        let mut g = Editor::new(b.clone()).unwrap();
        same(&g.notes_page(), &x);
        same(&notes_page::of_package(&mut Package::from_bytes(b).unwrap()), &x);
        let mut y = g.notes_page();
        (y.header, y.number, y.date) = (String::new(), false, Some(FooterDate::Fixed("May & June".into())));
        g.set_notes_page(&y).unwrap();
        let mut h = Editor::new(g.bytes().unwrap()).unwrap();
        same(&h.notes_page(), &y);
        // Another letter leaves the header as it was, and another text keeps its look.
        let part = "ppt/notesMasters/notesMaster1.xml";
        let of = |b: Vec<u8>| String::from_utf8(Package::from_bytes(b).unwrap().part(part).unwrap()).unwrap();
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        let s = String::from_utf8(q.part(part).unwrap()).unwrap();
        let run = |look: &str, t: &str| format!("<a:r><a:rPr lang=\"es-ES\"{look}<a:t>{t}</a:t></a:r>");
        let k = s.find("Course").unwrap();
        let (from, to) = (s[..k].rfind("<a:p>").unwrap(), k + s[k..].find("</a:p>").unwrap());
        let two = format!("<a:p><a:pPr algn=\"ctr\"/>{}{}", run(" b=\"1\"/>", "Course"), run("/>", " two"));
        q.set(part, format!("{}{two}{}", &s[..from], &s[to..]).into_bytes());
        let mut k = Editor::new(q.write().unwrap()).unwrap();
        let mut z = k.notes_page();
        assert_eq!(z.header, "Course two");
        z.letters = 20.;
        k.set_notes_page(&z).unwrap();
        assert!(of(k.bytes().unwrap()).contains(&two));
        z.header = "Another".into();
        k.set_notes_page(&z).unwrap();
        let s = of(k.bytes().unwrap());
        assert!(s.contains(&format!("<a:p><a:pPr algn=\"ctr\"/>{}</a:p>", run(" b=\"1\"/>", "Another"))), "{s}");
        // The number is that of the slides.
        h.set_first_number(5).unwrap();
        assert_eq!((h.notes_page().first, notes_page::of_package(&mut Package::from_bytes(h.bytes().unwrap()).unwrap()).first), (5, 5));
        // The pages of a presentation without notes keep it too.
        assert!(e.undo(false) && e.undo(false));
        same(&e.notes_page(), &before);
        h.set_notes_page(&x).unwrap();
        same(&Editor::new(h.bytes().unwrap()).unwrap().notes_page(), &x);
    }

    #[test]
    fn handouts_with_a_header_of_their_own() {
        let mut e = Editor::blank();
        let mut x = e.notes_page();
        x.header = "Course".into();
        e.set_notes_page(&x).unwrap();
        // Nothing of its own is written while it says the same.
        assert!(!Package::from_bytes(e.bytes().unwrap()).unwrap().exists("ppt/handoutMasters/handoutMaster1.xml"));
        x.handout = Some(Box::new(Edges { header: "For you".into(), footer: "Foot".into(), date: None, number: true }));
        e.set_notes_page(&x).unwrap();
        assert_eq!(e.notes_page().handout, x.handout);
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b.clone()).unwrap();
        assert!(String::from_utf8(q.part("ppt/presentation.xml").unwrap()).unwrap().contains("handoutMasterIdLst"));
        let read = notes_page::of_package(&mut q);
        assert_eq!((read.handout.clone(), read.header.as_str(), read.of_handouts().header.as_str()), (x.handout.clone(), "Course", "For you"));
        assert!(e.undo(false) && e.notes_page().handout.is_none() && e.undo(true));
        // Again those of the notes, and they go on being it.
        let mut g = Editor::new(b).unwrap();
        x.handout = None;
        g.set_notes_page(&x).unwrap();
        x.header = "Another".into();
        g.set_notes_page(&x).unwrap();
        let mut h = Editor::new(g.bytes().unwrap()).unwrap();
        let y = h.notes_page();
        assert_eq!((y.handout, y.header.as_str()), (None, "Another"));
    }
}
