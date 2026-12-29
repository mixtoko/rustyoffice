//! What a click does during the show: links of shapes and of texts to web pages, to other slides
//! and to moves of the show.
use super::*;
use crate::link::{self, ClickAction, JUMPS};

/// The `p:cNvPr` of a shape.
pub(super) fn cnvpr(s: &mut Elem) -> Option<&mut Elem> {
    s.elems_mut().find(|e| e.local().starts_with("nv"))?.child_mut("cNvPr")
}

/// A click that leads nowhere, but may make a sound.
pub(super) const NO_ACTION: &str = "ppaction://noaction";
/// Longest text under the pointer.
const MAX_TIP: usize = 255;
fn clean_tip(t: &str) -> String {
    t.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_TIP).collect::<String>().trim().to_string()
}

impl Editor {
    /// What the target of a drawn link does, if its slide is still there.
    pub fn action_of(&self, target: &str) -> Option<ClickAction> {
        if let Some(p) = link::slide_part(target) {
            return self.state.slides.iter().position(|d| key(&d.part) == key(p)).map(ClickAction::Slide);
        }
        if let Some(j) = link::jump(target) {
            return Some(ClickAction::Jump(j));
        }
        if let Some(id) = target.strip_prefix(link::SLIDE_ID) {
            return self.slide_of_id(id).map(ClickAction::Slide);
        }
        if let Some(id) = target.strip_prefix(link::SECTION) {
            return self.section_of_id(id).map(|v| ClickAction::Slide(v.start));
        }
        if ooxml::is_safe_link(target) {
            return Some(ClickAction::Web(target.into()));
        }
        (!target.starts_with('#') && ooxml::is_file_link(target)).then(|| ClickAction::File(target.into()))
    }
    fn target_of(&self, part: &str, rels: &Tree, h: &Elem) -> Option<ClickAction> {
        let r = list_rels(rels, dir_of(part));
        let t = link::of(&h.attr("action").unwrap_or_default(), h.attr("id").and_then(|i| r.get(&i)))?;
        self.action_of(&t)
    }
    /// What a click on a shape does.
    pub fn click_action(&mut self, i: usize, id: u32) -> Option<ClickAction> {
        let part = self.d(i)?.part.clone();
        self.load(i).ok()?;
        let x = self.d(i)?.x.as_deref()?;
        let mut s = scoped(&x.0)?.elems().find(|e| e.id == id)?.clone();
        let h = cnvpr(sites_mut(&mut s).into_iter().next()?)?.child("hlinkClick")?.clone();
        self.target_of(&part, &x.1, &h)
    }
    /// What a click action of a shape says under the pointer.
    pub fn click_tip(&mut self, i: usize, id: u32) -> Option<String> {
        self.load(i).ok()?;
        let x = self.d(i)?.x.as_deref()?;
        let mut s = scoped(&x.0)?.elems().find(|e| e.id == id)?.clone();
        cnvpr(sites_mut(&mut s).into_iter().next()?)?.child("hlinkClick")?.attr("tooltip")
    }
    /// The same of the link at a place of a body.
    pub fn link_tip(&mut self, i: usize, body: u32, pos: BodyPos) -> Option<String> {
        self.load(i).ok()?;
        let x = self.d(i)?.x.as_deref()?;
        text_edit::link_at(x.0.root.find(body)?, pos)?.0.attr("tooltip")
    }
    /// The attributes of an `a:hlinkClick` that does `c`: relationship and action.
    fn link_attrs(&mut self, i: usize, c: &ClickAction) -> R<(String, String)> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let (kind, target, external, action) = match c {
            ClickAction::Jump(k) => return Ok((String::new(), format!("ppaction://hlinkshowjump?jump={}", JUMPS.get(*k).ok_or("no existe esa acción")?.0))),
            ClickAction::Slide(k) => ("slide", self.state.slides.get(*k).ok_or("no existe esa diapositiva")?.part.clone(), false, "ppaction://hlinksldjump"),
            ClickAction::Web(u) => {
                if !ooxml::is_safe_link(u) {
                    return Err("solo se admiten direcciones web y de correo".into());
                }
                ("hyperlink", u.clone(), true, "")
            }
            ClickAction::File(u) => {
                if !ooxml::is_file_link(u) {
                    return Err("eso no es un archivo".into());
                }
                ("hyperlink", u.trim().to_string(), true, "ppaction://hlinkfile")
            }
        };
        let id = add_rel(&mut self.touch(i)?.1, dir_of(&part), kind, &target, external);
        Ok((id, action.into()))
    }
    /// What a click on these shapes does in the show; nothing if `None`.
    pub fn set_click_action(&mut self, i: usize, ids: &[u32], c: Option<&ClickAction>) -> R<()> {
        self.set_click_action_and_tip(i, ids, c, None)
    }
    /// The same with what is read under the pointer: that it had if `None`.
    pub fn set_click_action_and_tip(&mut self, i: usize, ids: &[u32], c: Option<&ClickAction>, tip: Option<&str>) -> R<()> {
        let new_tip = tip.map(clean_tip);
        self.make(None, |e| {
            let attrs = c.map(|c| e.link_attrs(i, c)).transpose()?;
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let r = prefix(&mut x.0.root, RNS, "r");
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    let Some(c) = cnvpr(s) else { continue };
                    // Video and sound are played with this same mark.
                    if c.child("hlinkClick").and_then(|h| h.attr("action")).is_some_and(|a| a.starts_with("ppaction://media")) {
                        return Err("el vídeo y el sonido ya usan el clic para reproducirse".into());
                    }
                    let tip = new_tip.clone().or_else(|| c.child("hlinkClick").and_then(|h| h.attr("tooltip"))).filter(|t| !t.is_empty());
                    // The sound it makes stays, also when it leads nowhere.
                    let sound = c.child("hlinkClick").and_then(|h| h.child("snd")).cloned();
                    c.remove("hlinkClick");
                    let (id, action) = match &attrs {
                        Some((id, action)) => (id.as_str(), action.as_str()),
                        None if sound.is_some() => ("", NO_ACTION),
                        None => continue,
                    };
                    let mut h = x.0.new(&format!("{pa}:hlinkClick"));
                    if let Some(t) = tip {
                        h.set_attr("tooltip", &t);
                    }
                    h.set_attr(&format!("{r}:id"), id);
                    if !action.is_empty() {
                        h.set_attr("action", action);
                    }
                    h.children.extend(sound.map(Child::E));
                    insert(c, h, &["hlinkClick", "hlinkHover", "extLst"]);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    /// Puts a link on a stretch of text (`None` takes it away), as one step to undo.
    pub fn link(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, target: Option<&ClickAction>) -> R<u32> {
        self.link_and_tip(i, shape, body, from, until, target, None)
    }
    /// The same with what is read under the pointer: that it had if `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn link_and_tip(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, target: Option<&ClickAction>, tip: Option<&str>) -> R<u32> {
        let tip = tip.map(clean_tip);
        self.make(None, |e| {
            let attrs = target.map(|c| e.link_attrs(i, c)).transpose()?;
            let x = e.touch(i)?;
            let r = prefix(&mut x.0.root, RNS, "r");
            let f = TextFormat::Link(attrs.map(|(id, action)| (format!("{r}:id"), id, action, tip)));
            let c = Self::body(&mut x.0, shape, body)?;
            with_body(&mut x.0, c, |a, t, p| text_edit::format_value(a, t, from, until, &f, p)).ok_or("el texto ya no está")?;
            Ok(c)
        })
    }
    /// The link at a place of a body, and the stretch it covers.
    pub fn link_range(&mut self, i: usize, body: u32, pos: BodyPos) -> Option<(ClickAction, BodyPos, BodyPos)> {
        let part = self.d(i)?.part.clone();
        self.load(i).ok()?;
        let x = self.d(i)?.x.as_deref()?;
        let (h, a, b) = text_edit::link_at(x.0.root.find(body)?, pos)?;
        Some((self.target_of(&part, &x.1, &h)?, a, b))
    }
    /// On saving: slides whose links lead to a slide that is no longer there are read, to be
    /// written without them.
    pub(super) fn load_dead_links(&mut self) -> R<()> {
        let current: HashSet<String> = self.state.slides.iter().map(|d| key(&d.part)).collect();
        if self.originals.iter().all(|p| current.contains(&key(p))) {
            return Ok(());
        }
        for i in 0..self.num() {
            let d = &self.state.slides[i];
            if d.x.is_none() {
                let part = d.part.clone();
                if self.q.relationships(&part).values().any(|r| r.kind == "slide" && !r.external && !current.contains(&key(&r.target))) {
                    self.load(i)?;
                }
            }
        }
        Ok(())
    }
    /// On saving: what is no slide and leads to one that is not there, as the button of a master
    /// that goes to the first one, is written without the link. What it was goes to `aside`.
    pub(super) fn without_dead_links(&mut self, current: &HashSet<String>, aside: &mut Vec<(String, Option<Change>)>) {
        let owners: Vec<String> = self.q.names().filter(|n| n.ends_with(".rels")).map(|n| n.trim_end_matches(".rels").replacen("_rels/", "", 1)).collect();
        for p in owners.into_iter().filter(|p| !current.contains(p) && *p != key(&self.pres_part)) {
            let rp = key(&rels_path(&p));
            if !self.q.relationships(&p).values().any(|r| r.kind == "slide" && !r.external && !current.contains(&key(&r.target))) {
                continue;
            }
            let mut read = |n: &str| self.q.part(n).ok().and_then(|b| Tree::read(&b).ok());
            let (Some(mut xml), Some(mut rels)) = (read(&p), read(&rp)) else { continue };
            drop_dead_links(&mut xml, &mut rels, dir_of(&p), current);
            for (n, t) in [(p, xml), (rp, rels)] {
                let before = self.q.changes.get(&n).cloned();
                // A part that is not in the file yet keeps the capitals of its name.
                let name = before.as_ref().map_or_else(|| n.clone(), |c| c.0.clone());
                self.q.set(&name, t.write());
                aside.push((n, before));
            }
        }
    }
}
/// A part changed in the package.
pub(super) type Change = (String, Option<Arc<Vec<u8>>>);
/// Takes away the links to slides that are not in `current`. Returns whether there were any.
/// Takes away the links to custom shows that are not `here`: by their number they would start another one.
pub(super) fn drop_show_links(xml: &mut Elem, here: &[String]) -> bool {
    let mut lost = false;
    xml.walk_mut(&mut |e| {
        let n = e.children.len();
        e.children.retain(|h| {
            let action = match h {
                Child::E(l) if l.local().starts_with("hlink") => l.attr("action"),
                _ => None,
            };
            let show = action.as_deref().and_then(|a| a.trim().strip_prefix("ppaction://customshow?id="));
            show.is_none_or(|s| here.iter().any(|k| k == s.split('&').next().unwrap_or_default()))
        });
        lost |= e.children.len() < n;
    });
    lost
}
pub(super) fn drop_dead_links(xml: &mut Tree, rels: &mut Tree, dir: &str, current: &HashSet<String>) -> bool {
    let dead: Vec<String> = list_rels(rels, dir).into_iter().filter(|(_, r)| r.kind == "slide" && !r.external && !current.contains(&key(&r.target))).map(|r| r.0).collect();
    if dead.is_empty() {
        return false;
    }
    rels.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| dead.contains(&i))));
    let rp = xml.root.namespace(RNS).unwrap_or("r".into());
    let attr = format!("{rp}:id");
    xml.root.walk_mut(&mut |e| e.children.retain(|h| !matches!(h, Child::E(l) if l.local().starts_with("hlink") && l.attr(&attr).is_some_and(|i| dead.contains(&i)))));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(e: &mut Editor, i: usize) -> Vec<ClickAction> {
        let p = e.draw(i, &mut Fonts::default()).unwrap().0;
        p.links.iter().filter_map(|l| e.action_of(&l.target)).collect()
    }
    #[test]
    fn the_link_of_a_turned_shape_is_where_it_is_seen() {
        let mut e = Editor::blank();
        let id = e.insert_shape(0, 0, [100., 200., 400., 100.]).unwrap();
        e.set_click_action(0, &[id], Some(&ClickAction::Web("https://example.org/a".into()))).unwrap();
        e.rotate_shapes(0, &[(id, [100., 200., 400., 100.], 90.)]).unwrap();
        let p = e.draw(0, &mut Fonts::default()).unwrap().0;
        let on = |x: f32, y: f32| p.links.iter().any(|l| l.holds(x, y));
        assert!(on(300., 420.) && on(300., 80.) && !on(120., 250.) && !on(480., 250.));
    }
    #[test]
    fn clicks_on_shapes() {
        let mut e = Editor::blank();
        e.duplicate(0).unwrap();
        e.duplicate(0).unwrap();
        let v: Vec<u32> = (0..3).map(|k| e.insert_shape(0, 0, [100. * k as f32, 0., 50., 50.]).unwrap()).collect();
        let all = [ClickAction::Slide(2), ClickAction::Jump(5), ClickAction::Web("https://example.org/a".into())];
        for (id, c) in v.iter().zip(&all) {
            e.set_click_action(0, &[*id], Some(c)).unwrap();
            assert_eq!(e.click_action(0, *id).as_ref(), Some(c));
        }
        assert_eq!(targets(&mut e, 0), all);
        assert!(e.set_click_action(0, &[v[0]], Some(&ClickAction::Web("file:///etc/passwd".into()))).is_err());
        // Moving the slide keeps the link; deleting it takes it away from what is written.
        e.move_slide(2, 1).unwrap();
        assert_eq!(e.click_action(0, v[0]), Some(ClickAction::Slide(1)));
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(targets(&mut e, 0).len(), 3);
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        e.delete_slide(1).unwrap();
        let mut f = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(targets(&mut f, 0), all[1..]);
        assert!(f.rels(0).unwrap().values().all(|r| r.kind != "slide"));
        // Undoing the deletion brings it back, also after having saved.
        e.undo(false);
        assert_eq!(targets(&mut e, 0).len(), 3);
        let id = e.draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().id;
        e.set_click_action(0, &[id], None).unwrap();
        assert_eq!(e.click_action(0, id), None);
    }
    #[test]
    fn links_of_texts() {
        let mut e = Editor::blank();
        e.duplicate(0).unwrap();
        let id = e.insert_text_box(0, [0., 0., 300., 50.]).unwrap();
        let body = e.draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().text.as_ref().unwrap().body;
        let p = |i| BodyPos { p: 0, i };
        e.write(0, id, body, p(0), p(0), "uno dos", &[]).unwrap();
        e.link(0, id, body, p(0), p(3), Some(&ClickAction::Slide(1))).unwrap();
        e.link(0, id, body, p(4), p(7), Some(&ClickAction::Jump(2))).unwrap();
        assert_eq!(e.link_range(0, body, p(1)), Some((ClickAction::Slide(1), p(0), p(3))));
        assert_eq!(e.link_range(0, body, p(6)), Some((ClickAction::Jump(2), p(4), p(7))));
        assert_eq!(targets(&mut e, 0), [ClickAction::Slide(1), ClickAction::Jump(2)]);
        // Its tooltip stays when the target changes, and goes when it is emptied.
        e.link_and_tip(0, id, body, p(0), p(3), Some(&ClickAction::Slide(1)), Some("<uno> & \"dos\"")).unwrap();
        e.link(0, id, body, p(0), p(3), Some(&ClickAction::Slide(0))).unwrap();
        assert_eq!((e.link_tip(0, body, p(1)).as_deref(), e.link_tip(0, body, p(5))), (Some("<uno> & \"dos\""), None));
        e.link_and_tip(0, id, body, p(0), p(3), Some(&ClickAction::Slide(1)), Some(" ")).unwrap();
        assert_eq!(e.link_tip(0, body, p(1)), None);
        e.link(0, id, body, p(0), p(7), None).unwrap();
        assert_eq!(targets(&mut e, 0), []);
    }
    #[test]
    fn programs_are_not_links() {
        assert_eq!(link::of("ppaction://program", None), None);
        assert_eq!(link::of("ppaction://macro?name=x", None), None);
        assert_eq!(link::of("ppaction://hlinkshowjump?jump=algo", None), None);
    }
}
