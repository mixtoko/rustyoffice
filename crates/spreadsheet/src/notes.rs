//! Cell comments (notes): write, change, remove, show or hide.
//! They go in two parts: the text in `commentsN.xml` and the box in a VML drawing.
use crate::edit::{err, Editor, R};
use crate::dump::{around, insert, ORDER};
use crate::{letters, cell_ref, Workbook, Range};
use ooxml::tree::{escape, Tree, Elem, Child};
use ooxml::parts::add_part;
use ooxml::xml::Node;
use std::collections::BTreeSet;
use std::sync::Arc;

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const VML: &str = "xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"";
pub(crate) const MAX_TEXT: usize = 32_767;

/// Cells with the note always visible, according to their VML drawing.
pub fn visible(vml: &Node) -> BTreeSet<(u32, u32)> {
    let mut v = BTreeSet::new();
    vml.walk(&mut |e| {
        if e.is("ClientData") && e.attr("ObjectType") == Some("Note") && e.child("Visible").is_some() {
            if let (Some(f), Some(c)) = (e.child("Row").and_then(|x| x.text.trim().parse().ok()), e.child("Column").and_then(|x| x.text.trim().parse().ok())) {
                v.insert((f, c));
            }
        }
    });
    v
}

fn anchor(f: u32, c: u32) -> String {
    format!("{}, 15, {}, 10, {}, 15, {}, 4", c + 1, f.saturating_sub(1), c + 3, f + 3)
}
/// The VML box of a new note.
fn shape(id: u32, f: u32, c: u32, show: bool) -> String {
    let (vis, mark) = if show { ("visible", "<x:Visible/>") } else { ("hidden", "") };
    format!(
        "<v:shape {VML} id=\"_x0000_s{id}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:108pt;height:59.25pt;z-index:{id};visibility:{vis}\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{}</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{f}</x:Row><x:Column>{c}</x:Column>{mark}</x:ClientData></v:shape>",
        anchor(f, c)
    )
}
const KIND_202: &str = "<v:shapetype xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>";

fn is_note(e: &Elem, f: u32, c: u32) -> bool {
    let n = |k: &str| e.child("ClientData").and_then(|d| d.child(k)).and_then(|x| x.text().trim().parse::<u32>().ok());
    e.is("shape") && e.child("ClientData").and_then(|d| d.attr("ObjectType")).as_deref() == Some("Note") && n("Row") == Some(f) && n("Column") == Some(c)
}
fn show_shape(e: &mut Elem, show: bool, mark: Elem) {
    let style = e.attr("style").unwrap_or_default();
    let mut parts: Vec<String> = style.split(';').filter(|p| !p.trim().starts_with("visibility")).map(String::from).collect();
    parts.push(format!("visibility:{}", if show { "visible" } else { "hidden" }));
    e.set_attr("style", &parts.join(";"));
    let Some(d) = e.child_mut("ClientData") else { return };
    d.remove("Visible");
    if show {
        let mut m = mark;
        let pre = d.prefix();
        m.name = if pre.is_empty() { "Visible".into() } else { format!("{pre}:Visible").into() };
        d.children.push(Child::E(m));
    }
}

/// Changes a text of several kinds of letters from `old` to `new`: what stays keeps its own, and what is new has
/// those of what it is written after. Not if it is not that text, or there is only one kind.
fn said_again(x: &mut Elem, old: &str, new: &str) -> bool {
    if x.child("t").is_some() || !x.elems().any(|r| r.is("r") && r.child("rPr").is_some()) {
        return false;
    }
    let said = |r: &Elem| r.child("t").map_or(String::new(), |t| {
        let mut t = t.text();
        ooxml::unescape(&mut t);
        t
    });
    let mut runs: Vec<String> = x.elems().filter(|r| r.is("r")).map(said).collect();
    // It is seen without the blanks around it, and after its author.
    let whole = runs.concat();
    let text = whole.trim();
    let lead = whole.len() - whole.trim_start().len();
    let Some(author) = old.strip_suffix(text).filter(|a| !text.is_empty() && (a.is_empty() || a.ends_with(":\n"))) else { return false };
    let Some(new) = new.strip_prefix(author).filter(|n| !n.trim().is_empty()) else { return false };
    let old = text;
    let same = |a: &mut dyn Iterator<Item = (char, char)>| a.take_while(|(a, b)| a == b).map(|c| c.0.len_utf8()).sum::<usize>();
    let before = same(&mut old.chars().zip(new.chars()));
    let after = same(&mut old[before..].chars().rev().zip(new[before..].chars().rev()));
    let (from, to) = (lead + before, lead + old.len() - after);
    let (mut at, mut put) = (0, false);
    let last = runs.len() - 1;
    for (k, r) in runs.iter_mut().enumerate() {
        let (a, b) = (at, at + r.len());
        at = b;
        let mut t = r[..from.clamp(a, b) - a].to_string();
        // At the edge of two, in the one before.
        if !put && (from <= b && (from > a || k == 0 || to > from && b > from) || k == last) {
            t += &new[before..new.len() - after];
            put = true;
        }
        t += &r[to.clamp(a, b) - a..];
        *r = t;
    }
    let mut runs = runs.into_iter();
    for r in x.elems_mut().filter(|r| r.is("r")) {
        if let (Some(t), Some(s)) = (r.child_mut("t"), runs.next()) {
            t.set_text(&ooxml::escape_x(&s));
            t.set_attr("xml:space", "preserve");
        }
    }
    x.children.retain(|h| !matches!(h, Child::E(r) if r.is("r") && r.child("t").is_none_or(|t| t.text().is_empty())));
    true
}

impl Editor {
    fn part_of(&mut self, i: usize, kind: &str) -> Option<(String, String)> {
        self.package.relationships(&self.parts[i]).iter().find(|r| r.1.kind == kind && !r.1.external).map(|(id, r)| (id.clone(), r.target.clone()))
    }
    /// Sets, changes (`Some`) or removes (`None`) the note of a cell.
    pub fn set_comment(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), text: Option<String>) -> R<()> {
        // Its thread goes, and what is left is a note.
        if l.sheets.get(i).is_some_and(|h| h.threads.contains_key(&(f, c))) && !self.is_csv() {
            return self.whole(l, (i, Range::single(f, c)), |s, l| {
                s.unrecorded(|s| {
                    s.note(l, i, (f, c), Some(None), None, None)?;
                    s.drop_thread(l, i, (f, c))?;
                    s.note(l, i, (f, c), Some(text), None, None)
                })
            });
        }
        self.note(l, i, (f, c), Some(text), None, None)
    }
    /// Leaves it always visible or only on hover.
    pub fn show_comment(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), show: bool) -> R<()> {
        if !l.sheets.get(i).is_some_and(|h| h.comments.contains_key(&(f, c))) {
            return Err("Esa celda no tiene comentario".into());
        }
        self.note(l, i, (f, c), None, Some(show), None)
    }
    /// `thread` is the author that says which thread the note is of.
    pub(crate) fn note(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), text: Option<Option<String>>, show: Option<bool>, thread: Option<&str>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda comentarios: guárdalo como Excel".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        let text = text.map(|t| t.map(|t| t.trim_end().chars().filter(|c| *c == '\n' || !c.is_control()).take(MAX_TEXT).collect::<String>()).filter(|t| !t.trim().is_empty()));
        if text.as_ref().is_some_and(|t| t.as_deref() == h.comments.get(&(f, c)).map(String::as_str)) && show.is_none() && thread.is_none() {
            return Ok(());
        }
        let cell = format!("{}{}", letters(c), f + 1);
        let old = h.comments.get(&(f, c)).cloned();
        let remove = matches!(text, Some(None));
        if remove && !h.comments.contains_key(&(f, c)) {
            return Ok(());
        }
        self.whole(l, (i, Range::single(f, c)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            // The text.
            if let Some(t) = &text {
                let part = match s.part_of(i, "comments") {
                    Some(p) => p.1,
                    None => {
                        let p = (1..).map(|k| format!("xl/comments{k}.xml")).find(|p| !s.package.exists(p)).unwrap_or_default();
                        let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<comments xmlns=\"{NS}\"><authors><author></author></authors><commentList/></comments>");
                        add_part(&mut s.package, &s.parts[i], &p, b.into_bytes(), "comments", "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml").map_err(err)?;
                        p
                    }
                };
                let mut a = Tree::read(&s.package.part(&part).map_err(err)?).map_err(err)?;
                let pre = match a.root.prefix() {
                    "" => String::new(),
                    p => format!("{p}:"),
                };
                let list = a.root.elems().position(|e| e.is("commentList"));
                if list.is_none() {
                    let e = a.new(&format!("{pre}commentList"));
                    a.root.children.push(Child::E(e));
                }
                // Empty author for new ones: RustyOffice does not know who is writing.
                let mut new_author = a.new(&format!("{pre}author"));
                if let Some(t) = thread {
                    new_author.set_text(t);
                }
                let mut ce = a.new(&format!("{pre}comment"));
                let of_threads: Vec<usize> = a.root.child("authors").iter().flat_map(|au| au.elems().enumerate()).filter(|x| x.1.text().starts_with("tc=")).map(|x| x.0).collect();
                let author = match a.root.child_mut("authors") {
                    Some(au) => match { let k = au.elems().position(|e| e.text() == thread.unwrap_or_default()); k } {
                        Some(k) => k,
                        None => {
                            let n = au.elems().count();
                            au.children.push(Child::E(new_author));
                            n
                        }
                    },
                    None => 0,
                };
                let new = t.as_ref().map(|t| a.from_text(&format!("<{pre}text xmlns{}=\"{NS}\"><{pre}t xml:space=\"preserve\">{}</{pre}t></{pre}text>", if pre.is_empty() { String::new() } else { format!(":{}", &pre[..pre.len() - 1]) }, escape(&ooxml::escape_x(t)))));
                let l2 = a.root.child_mut("commentList").expect("puesta arriba");
                let es = |e: &Elem| e.is("comment") && e.attr("ref").and_then(|r| cell_ref(&r)) == Some((f, c));
                let present = l2.children.iter().position(|h| matches!(h, Child::E(e) if es(e)));
                match (present, new) {
                    (Some(k), Some(x)) => {
                        if let Some(Child::E(e)) = l2.children.get_mut(k) {
                            if !e.child_mut("text").is_some_and(|x| said_again(x, old.as_deref().unwrap_or_default(), t.as_deref().unwrap_or_default())) {
                                e.remove("text");
                                e.children.insert(0, Child::E(x));
                            }
                            // It was when the text before was written.
                            e.remove_attr("date");
                            if thread.is_some() || e.attr("authorId").and_then(|k| k.parse::<usize>().ok()).is_some_and(|k| of_threads.contains(&k)) {
                                e.set_attr("authorId", &author.to_string());
                            }
                        }
                    }
                    (Some(k), None) => {
                        l2.children.remove(k);
                    }
                    (None, Some(x)) => {
                        ce.children.push(Child::E(x));
                        ce.set_attr("ref", &cell);
                        ce.set_attr("authorId", &author.to_string());
                        // In order of rows and columns, as Excel leaves them.
                        let k = l2.children.iter().position(|h| matches!(h, Child::E(x) if x.is("comment") && x.attr("ref").and_then(|r| cell_ref(&r)).is_some_and(|q| q > (f, c)))).unwrap_or(l2.children.len());
                        l2.children.insert(k, Child::E(ce));
                    }
                    (None, None) => {}
                }
                s.package.set(&part, a.write());
            }
            // The box.
            // The other drawing of this kind is that of the headers.
            let logos = l.sheets[i].print.logos.part.clone();
            let own = s.package.relationships(&s.parts[i]).iter().find(|r| r.1.kind == "vmlDrawing" && !r.1.external && r.1.target != logos).map(|(id, r)| (id.clone(), r.target.clone()));
            let vml = match own {
                Some(p) => p,
                None => {
                    let p = (1..).map(|k| format!("xl/drawings/vmlDrawing{k}.vml")).find(|p| !s.package.exists(p)).unwrap_or_default();
                    let b = format!("<xml {VML}><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{}\"/></o:shapelayout></xml>", i + 1);
                    let id = add_part(&mut s.package, &s.parts[i], &p, b.into_bytes(), "vmlDrawing", "application/vnd.openxmlformats-officedocument.vmlDrawing").map_err(err)?;
                    (id, p)
                }
            };
            let Ok(mut a) = Tree::read(&ooxml::form_controls::well_formed(s.package.part(&vml.1).map_err(err)?)) else { return Err("Esta hoja tiene un dibujo de notas que RustyOffice no sabe cambiar".into()) };
            let any = a.root.elems().any(|e| is_note(e, f, c));
            if remove {
                a.root.children.retain(|h| !matches!(h, Child::E(e) if is_note(e, f, c)));
            } else if any {
                if let Some(v) = show {
                    let m = a.new("Visible");
                    if let Some(e) = a.root.elems_mut().find(|e| is_note(e, f, c)) {
                        show_shape(e, v, m);
                    }
                }
            } else {
                if !a.root.elems().any(|e| e.is("shapetype") && e.attr("id").as_deref() == Some("_x0000_t202")) {
                    let t = a.from_text(KIND_202);
                    let k = a.root.children.iter().position(|h| matches!(h, Child::E(e) if e.is("shape"))).unwrap_or(a.root.children.len());
                    a.root.children.insert(k, Child::E(t));
                }
                let mut id = 1024 * (i as u32 + 1);
                a.root.walk(&mut |e| {
                    if let Some(n) = e.attr("id").and_then(|v| v.strip_prefix("_x0000_s").and_then(|n| n.parse::<u32>().ok())) {
                        id = id.max(n);
                    }
                });
                let e = a.from_text(&shape(id + 1, f, c, show.unwrap_or(false)));
                a.root.children.push(Child::E(e));
            }
            s.package.set(&vml.1, a.write());
            // The sheet points to the drawing.
            let part = s.parts[i].clone();
            let x = crate::chunks::text(&s.package.part(&part).map_err(err)?).map_err(err)?;
            if !x.contains("legacyDrawing ") && !x.contains("legacyDrawing>") {
                let (n, ()) = around(
                    &x,
                    |a, pre| {
                        let e = a.from_text(&format!("<{pre}legacyDrawing xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"{}\"/>", vml.0));
                        insert(&mut a.root, e, ORDER);
                        Ok(())
                    },
                    |f, _, o| {
                        o.push_str(f);
                        Ok(())
                    },
                )
                .map_err(err)?;
                s.package.set(&part, n.into_bytes());
            }
            let h = Arc::make_mut(&mut l.sheets[i]);
            match &text {
                Some(Some(t)) => {
                    h.comments.insert((f, c), t.clone());
                }
                Some(None) => {
                    h.comments.remove(&(f, c));
                    h.visible_notes.remove(&(f, c));
                }
                None => {}
            }
            match show {
                Some(true) => {
                    h.visible_notes.insert((f, c));
                }
                Some(false) => {
                    h.visible_notes.remove(&(f, c));
                }
                None => {}
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        Workbook::from_package(&mut q, &mut |_| {}).unwrap()
    }

    #[test]
    fn set_change_show_and_remove() {
        let mut q = crate::blank::template("Hoja1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.set_comment(&mut l, 0, (1, 1), Some("Revisar\ncon & cuidado".into())).unwrap();
        e.set_comment(&mut l, 0, (0, 3), Some("Otra _x0041_".into())).unwrap();
        e.show_comment(&mut l, 0, (0, 3), true).unwrap();
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].comments.get(&(1, 1)).map(String::as_str), Some("Revisar\ncon & cuidado"));
        assert_eq!(r.sheets[0].comments.get(&(0, 3)).map(String::as_str), Some("Otra _x0041_"));
        assert_eq!(r.sheets[0].visible_notes.iter().copied().collect::<Vec<_>>(), [(0, 3)]);
        // The package stays well formed: sheet with its drawing, and the notes in order.
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let sheet = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(sheet.contains("<legacyDrawing"));
        let n = q.xml("xl/comments1.xml").unwrap();
        let refs: Vec<String> = n.child("commentList").unwrap().all_items("comment").filter_map(|c| c.attr("ref").map(String::from)).collect();
        assert_eq!(refs, ["D1", "B2"]);
        // Change, hide and remove.
        e.set_comment(&mut l, 0, (1, 1), Some("Hecho".into())).unwrap();
        e.show_comment(&mut l, 0, (0, 3), false).unwrap();
        e.set_comment(&mut l, 0, (0, 3), None).unwrap();
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].comments.iter().map(|x| (*x.0, x.1.as_str())).collect::<Vec<_>>(), [((1, 1), "Hecho")]);
        assert!(r.sheets[0].visible_notes.is_empty());
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].comments.len(), 2);
    }

    #[test]
    fn what_stays_keeps_its_letters() {
        let r = |b: &str, t: &str| format!("<r>{b}<t xml:space=\"preserve\">{t}</t></r>");
        for (old, new, runs) in [
            ("Ana:\nOne two", "Ana:\nOne two three", ["Ana:", "\nOne ", "two three"]),
            ("Ana:\nOne two", "Ana:\nTwo", ["Ana:", "\nT", "wo"]),
            ("Ana:\nOne two", "Bea and Ana:\nOne two", ["Bea and Ana:", "\nOne ", "two"]),
            ("Ana:\nOne two", "Ana:\nOne, two", ["Ana:", "\nOne, ", "two"]),
            ("Ana:\nOne two", "Ana:\nO _x0041_ two", ["Ana:", "\nO _x0041_ ", "two"]),
        ] {
            let mut a = Tree::read(format!("<text xmlns=\"{NS}\">{}{}{}</text>", r("<rPr><b/></rPr>", "Ana:"), r("", "\nOne "), r("<rPr><i/></rPr>", "two")).as_bytes()).unwrap();
            assert!(said_again(&mut a.root, old, new), "{new}");
            let v: Vec<String> = a.root.elems().map(|r| r.child("t").map(|t| { let mut t = t.text(); ooxml::unescape(&mut t); t }).unwrap()).collect();
            assert_eq!(v, runs, "{new}");
            assert_eq!(v.concat(), new);
        }
        // With its author before, which is not in it.
        let mut a = Tree::read(format!("<text xmlns=\"{NS}\">{}</text>", r("<rPr><b/></rPr>", " all ")).as_bytes()).unwrap();
        assert!(said_again(&mut a.root, "Ana:\nall", "Ana:\nall of it"));
        assert_eq!(a.root.child("r").unwrap().child("t").unwrap().text(), " all of it ");
        assert!(!said_again(&mut a.root, "Ana:\nother", "Ana:\nall"));
        // One that is longer than what fits in a label is read whole.
        let long = "word ".repeat(2000);
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.set_comment(&mut l, 0, (1, 1), Some(long.clone())).unwrap();
        assert_eq!(reread(&mut e, &l).sheets[0].comments[&(1, 1)], long.trim());
    }

    #[test]
    fn excel_ones_keep_their_author() {
        let mut q = crate::blank::template("H");
        let rel = |t: &str| format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{t}");
        q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id='a' Type='{}' Target='../c.xml'/><Relationship Id='b' Type='{}' Target='../drawings/v.vml'/></Relationships>", rel("comments"), rel("vmlDrawing")).into_bytes());
        q.set("xl/c.xml", format!("<comments xmlns=\"{NS}\"><authors><author>Ana</author></authors><commentList><comment ref='B2' authorId='0'><text><r><rPr><b/></rPr><t>Ana:</t></r><r><t>\nMira</t></r></text></comment></commentList></comments>").into_bytes());
        q.set("xl/drawings/v.vml", format!("<xml {VML}><v:shape id=\"_x0000_s1025\" type=\"#_x0000_t202\" style=\"visibility:hidden\"><x:ClientData ObjectType=\"Note\"><x:Row>1</x:Row><x:Column>1</x:Column></x:ClientData></v:shape></xml>").into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        assert_eq!(l.sheets[0].comments.get(&(1, 1)).map(String::as_str), Some("Ana:\nMira"));
        e.set_comment(&mut l, 0, (1, 1), Some("Ana:\nMira bien".into())).unwrap();
        e.show_comment(&mut l, 0, (1, 1), true).unwrap();
        e.set_comment(&mut l, 0, (4, 0), Some("Nueva".into())).unwrap();
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].comments.get(&(1, 1)).map(String::as_str), Some("Ana:\nMira bien"));
        assert_eq!(r.sheets[0].comments.get(&(4, 0)).map(String::as_str), Some("Nueva"));
        assert!(r.sheets[0].visible_notes.contains(&(1, 1)));
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let v = String::from_utf8(q.part("xl/drawings/v.vml").unwrap().to_vec()).unwrap();
        assert!(v.contains("_x0000_s1026") && v.contains("_x0000_t202") && v.contains("visibility:visible"));
    }
}
