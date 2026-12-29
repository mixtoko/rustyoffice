//! Changes to the layers of a drawing that reach its shapes (a layer renamed or taken away), the
//! page as it is printed, and the name and description of a shape.
use super::*;

/// Puts a new shape in the layer being drawn on.
pub(super) fn assign(x: &mut Tree, f: &mut Elem, pp: &str, layer: Option<&str>) {
    if let Some(o) = layer.and_then(|_| page::odf_ext_mut(x, f, pp)) {
        o.set_attr("layer", layer.unwrap_or_default());
    }
}
fn is_layer(e: &Elem, old: &str) -> bool {
    e.is("odf") && e.attr("layer").as_deref() == Some(old)
}

impl Editor {
    /// The layer of the new shapes, while there is one of that name.
    pub(super) fn drawn_on(&self) -> Option<String> {
        self.active_layer.clone().filter(|a| self.layers().iter().any(|l| l.name == *a))
    }
    /// Replaces the layers. `moves`: what each layer renamed or removed is called now, `None` for
    /// the default one, where its shapes go. One undo step.
    pub fn change_layers(&mut self, layers: Vec<Layer>, moves: &[(String, Option<String>)]) -> R<()> {
        self.group(|e| {
            for i in 0..if moves.is_empty() { 0 } else { e.num() } {
                let mut any = false;
                e.xml(i)?.0.root.walk(&mut |c| any |= moves.iter().any(|m| is_layer(c, &m.0)));
                if !any {
                    continue;
                }
                e.make(None, |e| {
                    e.touch(i)?.0.root.walk_mut(&mut |c| {
                        // One move only: names can be swapped.
                        if let Some(m) = moves.iter().find(|m| is_layer(c, &m.0)) {
                            match &m.1 {
                                Some(n) => c.set_attr("layer", n),
                                None => c.remove_attr("layer"),
                            }
                        }
                    });
                    Ok(())
                })?;
            }
            e.poner_capas(layers)
        })
    }
    /// The page as it is printed, when it is not as it is seen: some layers are only for the
    /// screen, and those that are not seen are not printed, whatever they say, as in LibreOffice. `None`
    /// when both are the same. On `paper`, and not in a PDF, as there, it is so with the shapes that say it too.
    pub fn printed(&mut self, i: usize, paper: bool, f: &mut Fonts) -> Option<Page> {
        let l = self.layers();
        let mut any = false;
        if paper {
            self.xml(i).ok()?.0.root.walk(&mut |e| any |= e.is("odf") && e.attr("display").is_some());
        }
        self.synchronize();
        if paper && !any {
            let rels = self.rels(i).ok()?;
            any = self.reader.behind_says_where(&mut self.q, f, rels);
        }
        if !any && l.iter().all(|l| !l.visible || l.printable) {
            return None;
        }
        let hidden = l.into_iter().filter(|l| !l.printable || !l.visible).map(|l| l.name).collect();
        let seen = std::mem::replace(&mut self.reader.layers.hidden, hidden);
        self.reader.layers.paper = paper;
        let p = self.page(i, f).ok();
        (self.reader.layers.hidden, self.reader.layers.paper) = (seen, false);
        p
    }
    /// The shapes in the opposite stacking order, in the places they have among the others.
    pub fn reverse_order(&mut self, i: usize, ids: &[u32]) -> R<()> {
        if ids.len() < 2 {
            return Err("hacen falta dos formas o más".into());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let at: Vec<usize> = t.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(f) if ids.contains(&f.id))).map(|x| x.0).collect();
            for k in 0..at.len() / 2 {
                t.children.swap(at[k], at[at.len() - 1 - k]);
            }
            Ok(())
        })
    }
    /// The layer that all these shapes are in, `None` for the default one. Nothing if they are in several.
    pub fn layer_of(&mut self, i: usize, ids: &[u32]) -> Option<Option<String>> {
        let x = self.xml(i).ok()?;
        let of = |f: &Elem| {
            let nv = f.elems().find(|e| e.local().starts_with("nv"))?.child("nvPr")?.child("extLst")?;
            nv.elems().find_map(|e| e.child("odf")).and_then(|o| o.attr("layer"))
        };
        let mut v = scoped(&x.0)?.elems().filter(|e| ids.contains(&e.id)).map(of);
        let first = v.next()?;
        v.all(|l| l == first).then_some(first)
    }
    /// Name, title and description of a shape.
    pub fn labels(&mut self, i: usize, id: u32) -> Option<[String; 3]> {
        let x = self.xml(i).ok()?;
        let f = scoped(&x.0)?.elems().find(|e| e.id == id)?;
        let c = f.elems().find(|e| e.local().starts_with("nv"))?.child("cNvPr")?;
        Some(["name", "title", "descr"].map(|k| c.attr(k).unwrap_or_default()))
    }
    /// Whether a shape says of itself that there is nothing to tell of it.
    pub fn decorative(&mut self, i: usize, id: u32) -> bool {
        self.xml(i).ok().and_then(|x| Some(super::accessibility::is_decorative(scoped(&x.0)?.elems().find(|e| e.id == id)?))).unwrap_or(false)
    }
    pub fn set_decorative(&mut self, i: usize, id: u32, on: bool) -> R<()> {
        if self.decorative(i, id) == on {
            return Ok(());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let new = x.0.from_text(&ooxml::decorative::ext_list(""));
            let f = Self::shape_mut(&mut x.0, id)?;
            let c = f.elems_mut().find(|e| e.local().starts_with("nv")).and_then(|n| n.child_mut("cNvPr")).ok_or("la forma está dañada")?;
            if let Some(l) = c.child_mut("extLst") {
                l.children.retain(|c| !matches!(c, ooxml::tree::Child::E(e) if e.child("decorative").is_some()));
                if on {
                    // Its prefix may be another one in this file.
                    let own = l.prefix() != "a";
                    l.children.extend(new.children.into_iter().map(|mut c| {
                        if let (true, ooxml::tree::Child::E(e)) = (own, &mut c) {
                            e.set_attr("xmlns:a", "http://schemas.openxmlformats.org/drawingml/2006/main");
                        }
                        c
                    }));
                } else if l.elems().next().is_none() {
                    c.remove("extLst");
                }
            } else if on {
                ooxml::tree::insert(c, new, &["hlinkClick", "hlinkHover", "extLst"]);
            }
            Ok(())
        })
    }
    pub fn set_labels(&mut self, i: usize, id: u32, v: &[String; 3]) -> R<()> {
        if self.labels(i, id).as_ref() == Some(v) {
            return Ok(());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let f = Self::shape_mut(&mut x.0, id)?;
            let c = f.elems_mut().find(|e| e.local().starts_with("nv")).and_then(|n| n.child_mut("cNvPr")).ok_or("la forma está dañada")?;
            for (k, v) in ["name", "title", "descr"].into_iter().zip(v) {
                let v: String = v.chars().filter(|c| !c.is_control() || *c == '\n').take(4000).collect();
                // The name is not optional.
                if v.trim().is_empty() && k != "name" {
                    c.remove_attr(k);
                } else {
                    c.set_attr(k, v.trim());
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(name: &str, visible: bool, printable: bool) -> Layer {
        Layer { name: name.into(), visible, printable, locked: false, says: Default::default() }
    }

    #[test]
    fn nothing_to_tell_of_a_shape() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
        let before = e.xml(0).unwrap().0.write();
        assert!(!e.decorative(0, a));
        e.set_decorative(0, a, true).unwrap();
        assert!(e.decorative(0, a));
        e.set_decorative(0, a, false).unwrap();
        assert!(e.xml(0).unwrap().0.write() == before);
        // Next to another extension, in a file that names the drawings in another way.
        let x = e.touch(0).unwrap();
        let other = x.0.from_text("<d:extLst xmlns:d=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><d:ext uri=\"x\"/></d:extLst>");
        let c = Editor::shape_mut(&mut x.0, a).unwrap().elems_mut().find(|e| e.local().starts_with("nv")).unwrap().child_mut("cNvPr").unwrap();
        c.children.push(ooxml::tree::Child::E(other));
        e.set_decorative(0, a, true).unwrap();
        let s = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        assert!(e.decorative(0, a) && s.contains("<d:ext uri=\"x\"/><a:ext uri=") && s.split("<a:ext uri=").nth(1).unwrap().split('>').next().unwrap().contains("xmlns:a="), "{s}");
        e.set_decorative(0, a, false).unwrap();
        assert!(!e.decorative(0, a) && String::from_utf8(e.xml(0).unwrap().0.write()).unwrap().contains("<d:ext uri=\"x\"/></d:extLst>"));
    }
    #[test]
    fn layers_renamed_removed_and_printed() {
        let mut e = Editor::blank_drawing();
        let mut f = Fonts::default();
        e.change_layers(vec![layer("A", true, true), layer("B", true, true)], &[]).unwrap();
        e.active_layer = Some("A".into());
        let a = e.insert_geometry(0, "a", "rect", [10., 10., 50., 50.]).unwrap();
        e.active_layer = Some("B".into());
        let b = e.insert_text_box(0, [100., 10., 50., 50.]).unwrap();
        e.write(0, b, 0, BodyPos::default(), BodyPos::default(), "b", &[]).unwrap();
        e.active_layer = None;
        let c = e.insert_geometry(0, "c", "rect", [200., 10., 50., 50.]).unwrap();
        let of = |e: &mut Editor| [a, b, c].map(|s| e.capa_de(0, s));
        assert_eq!(of(&mut e), [Some("A".into()), Some("B".into()), None]);
        // A dimension line too, which goes to its own layer when none is chosen.
        for (on, is) in [(Some("B"), "B"), (None, "measurelines")] {
            e.active_layer = on.map(String::from);
            let d = e.insertar_cota(0, (10., 100.), (90., 100.)).unwrap();
            assert_eq!(e.capa_de(0, d).as_deref(), Some(is));
            e.undo(false);
        }
        // Swapped names, then one taken away: one step each.
        e.change_layers(vec![layer("B", true, true), layer("A", true, true)], &[("A".into(), Some("B".into())), ("B".into(), Some("A".into()))]).unwrap();
        assert_eq!(of(&mut e), [Some("B".into()), Some("A".into()), None]);
        e.change_layers(vec![layer("A", true, false)], &[("B".into(), None)]).unwrap();
        assert_eq!(of(&mut e), [None, Some("A".into()), None]);
        // Seen, not printed.
        assert_eq!(e.draw(0, &mut f).unwrap().1.len(), 3);
        let seen = e.page(0, &mut f).unwrap().commands.len();
        assert!(e.printed(0, false, &mut f).is_some());
        e.change_layers(vec![layer("Z", false, true)], &[("A".into(), Some("Z".into()))]).unwrap();
        assert_eq!(e.draw(0, &mut f).unwrap().1.len(), 2);
        // Hidden, it is not printed either, and that is what is seen.
        assert!(e.printed(0, false, &mut f).is_none() && e.printed(0, true, &mut f).is_none());
        assert!(e.page(0, &mut f).unwrap().commands.len() < seen);
        // Those four of LibreOffice: only what is seen and printed goes to a PDF or to the paper.
        for (visible, printable, there) in [(true, true, true), (true, false, false), (false, true, false), (false, false, false)] {
            e.change_layers(vec![layer("Z", visible, printable), layer("Y", true, false)], &[]).unwrap();
            for paper in [false, true] {
                assert_eq!(e.printed(0, paper, &mut f).unwrap().commands.len() == seen, there, "{visible} {printable} {paper}");
            }
            e.undo(false);
        }
        assert!(e.undo(false) && e.undo(false));
        assert_eq!(of(&mut e), [Some("B".into()), Some("A".into()), None]);
        assert!(e.printed(0, false, &mut f).is_none());
    }

    /// LibreOffice does not show a shape that is only for the printer, nor puts it in a PDF.
    #[test]
    fn what_is_only_for_the_printer_is_printed() {
        let mut e = Editor::blank_drawing();
        let mut f = Fonts::default();
        let v = [10., 100., 200.].map(|x| e.insert_geometry(0, "a", "rect", [x, 10., 50., 50.]).unwrap());
        e.make(None, |e| {
            let x = e.touch(0)?;
            for (id, k) in [(v[0], "printer"), (v[1], "screen")] {
                let mut s = Editor::shape_mut(&mut x.0, id)?.clone();
                page::odf_ext_mut(&mut x.0, &mut s, "p").ok_or("no extension")?.set_attr("display", k);
                if k == "printer" {
                    s.elems_mut().find(|e| e.local().starts_with("nv")).and_then(|n| n.child_mut("cNvPr")).ok_or("no name")?.set_attr("hidden", "1");
                }
                *Editor::shape_mut(&mut x.0, id)? = s;
            }
            Ok(())
        })
        .unwrap();
        // The screen one and the other; a PDF is as what is seen; on paper, the printer one and the other.
        let places = |p: &Page| p.commands.iter().filter_map(|c| if let render::Command::Figure(g) = c { Some(g.contours[0].0.iter().map(|q| q.0).fold(f32::MAX, f32::min).round() as i32) } else { None }).collect::<Vec<_>>();
        let seen = places(&e.page(0, &mut f).unwrap());
        assert_eq!(seen, [100, 200]);
        assert!(e.printed(0, false, &mut f).is_none());
        assert_eq!(places(&e.printed(0, true, &mut f).unwrap()), [10, 200]);
        assert_eq!(places(&e.page(0, &mut f).unwrap()), seen);
    }

    #[test]
    fn order_and_labels() {
        let mut e = Editor::blank_drawing();
        let v: Vec<u32> = (0..4).map(|k| e.insert_geometry(0, "x", "rect", [10. * k as f32, 10., 50., 50.]).unwrap()).collect();
        e.reverse_order(0, &[v[0], v[2], v[3]]).unwrap();
        let ids: Vec<u32> = e.draw(0, &mut Fonts::default()).unwrap().1.iter().map(|s| s.id).collect();
        assert_eq!(ids, [v[3], v[1], v[2], v[0]]);
        let l = ["Caja <1>".to_string(), "Título".into(), "Dos\nlíneas".into()];
        e.set_labels(0, v[0], &l).unwrap();
        assert_eq!(e.labels(0, v[0]).unwrap(), l);
        let n = e.version(0);
        e.set_labels(0, v[0], &l).unwrap();
        assert_eq!(e.version(0), n);
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(e.draw(0, &mut Fonts::default()).unwrap().1.len(), 4);
        assert!((0..100).any(|id| e.labels(0, id).as_ref() == Some(&l)));
    }
}
