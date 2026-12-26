//! The placeholders of the masters and of their layouts: new ones, those that were taken away and
//! come back, and new layouts with nothing but the title and the footer.
use super::master::{Class, MasterInfo};
use super::*;

const CT_LAYOUT: &str = "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml";
/// Layouts that a master has at most (as many as are read).
const MOST_LAYOUTS: usize = 100;
/// Placeholders that a layout has at most.
const MOST: usize = 60;
/// The numbers of the placeholders that are not in the master begin here, as in PowerPoint.
const FIRST_INDEX: u32 = 13;

/// What a placeholder is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    Content,
    Text,
    Picture,
    Chart,
    Table,
    Media,
    Title,
    /// The text of the master.
    Body,
    Date,
    Footer,
    Number,
}
impl Holder {
    /// Those that a layout can have as many of as wanted.
    pub const FREE: [Holder; 6] = [Holder::Content, Holder::Text, Holder::Picture, Holder::Chart, Holder::Table, Holder::Media];
    /// Those that there is one of, in a layout and in a master.
    pub const OF_LAYOUT: [Holder; 4] = [Holder::Title, Holder::Date, Holder::Footer, Holder::Number];
    pub const OF_MASTER: [Holder; 5] = [Holder::Title, Holder::Body, Holder::Date, Holder::Footer, Holder::Number];

    fn kind(self) -> &'static str {
        match self {
            Holder::Content => "obj",
            Holder::Text | Holder::Body => "body",
            Holder::Picture => "pic",
            Holder::Chart => "chart",
            Holder::Table => "tbl",
            Holder::Media => "media",
            Holder::Title => "title",
            Holder::Date => "dt",
            Holder::Footer => "ftr",
            Holder::Number => "sldNum",
        }
    }
    fn is(self, kind: &str) -> bool {
        self.kind() == kind || self == Holder::Title && kind == "ctrTitle"
    }
}
/// Name and words of one that is put in a layout.
fn words_of(h: Holder) -> (&'static str, String) {
    let line = |s: &'static str| format!("<a:p><a:r><a:rPr lang=\"es-ES\"/><a:t>{}</a:t></a:r></a:p>", ooxml::word(s));
    match h {
        Holder::Content => ("Contenido", ooxml::body_levels()),
        Holder::Text | Holder::Body => ("Texto", ooxml::body_levels()),
        Holder::Picture => ("Imagen", line("Imagen")),
        Holder::Chart => ("Gráfico", line("Gráfico")),
        Holder::Table => ("Tabla", line("Tabla")),
        Holder::Media => ("Multimedia", line("Multimedia")),
        Holder::Title => ("Título", ooxml::title_line()),
        Holder::Date => ("Fecha", String::new()),
        Holder::Footer => ("Pie de página", String::new()),
        Holder::Number => ("Número de diapositiva", String::new()),
    }
}
/// Those in a master or a layout, with their number.
fn there(root: &Elem) -> Vec<(u32, String, Option<String>)> {
    tree_of(root).into_iter().flat_map(|t| t.elems()).filter_map(|f| placeholder_of(f).map(|p| (f.id, p.0, p.1))).collect()
}

impl Editor {
    fn holder_info(&mut self, i: usize) -> R<MasterInfo> {
        self.ensure_masters();
        i.checked_sub(MASTER).and_then(|k| self.state.infos.get(k)).filter(|x| x.class != Class::Theme).cloned().ok_or_else(|| "no existe ese patrón".into())
    }
    /// Which of those that there is one of a master or a layout has.
    pub fn has_holder(&mut self, i: usize, h: Holder) -> bool {
        self.xml(i).is_ok_and(|x| there(&x.0.root).iter().any(|p| h.is(&p.1)))
    }
    /// A new placeholder in a layout, or one that a master or a layout lacks, as it is in a new
    /// presentation. Returns the shape.
    pub fn insert_holder(&mut self, i: usize, h: Holder) -> R<u32> {
        let info = self.holder_info(i)?;
        let layout = info.class == Class::Layout;
        let free = Holder::FREE.contains(&h);
        if free && !layout || h == Holder::Body && layout {
            return Err("eso va en los diseños, no en el patrón".into());
        }
        let (w, hh) = self.sizes();
        // What the master says of it is what the layout has.
        let master = MASTER + info.master;
        let inherits = layout && !free && self.has_holder(master, h);
        let all = there(&self.xml(i)?.0.root);
        if !free && all.iter().any(|p| h.is(&p.1)) {
            return Err("ya lo tiene".into());
        }
        if all.len() >= MOST {
            return Err("ya tiene demasiados marcadores".into());
        }
        let index = |from: u32| (from..).find(|n| all.iter().all(|p| p.2.as_deref() != Some(&n.to_string()))).unwrap_or(from);
        let shape = if free {
            let (name, words) = words_of(h);
            let kind = if h == Holder::Content { String::new() } else { format!(" type=\"{}\"", h.kind()) };
            // One after another they do not cover each other whole.
            let step = 18. * (all.iter().filter(|p| Holder::FREE.iter().any(|f| f.is(&p.1))).count() % 8) as f32;
            let at = xfrm_xml([w * 0.25 + step, hh * 0.32 + step, w * 0.45, hh * 0.4]);
            format!("<p:sp><p:nvSpPr><p:cNvPr id=\"0\" name=\"{}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph{kind} sz=\"quarter\" idx=\"{}\"/></p:nvPr></p:nvSpPr><p:spPr>{at}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>{words}</p:txBody></p:sp>", ooxml::word(name), index(FIRST_INDEX))
        } else {
            String::new()
        };
        let lang = crate::text_language();
        self.make(None, |e| {
            let mut x = if free { Tree::read(format!("<p:x {NS}>{shape}</p:x>").as_bytes()).map_err(err)?.root } else { template::holder(h.kind(), inherits).ok_or("no existe ese marcador")? };
            let f = x.elems_mut().next().ok_or("no existe ese marcador")?;
            if !free && !inherits {
                template::scale_to(f, w, hh);
            }
            if layout && !free && h != Holder::Title {
                let n = index(10).to_string();
                f.walk_mut(&mut |e| {
                    if e.is("ph") {
                        e.set_attr("idx", &n);
                    }
                });
            }
            let (n, called) = (next_cnv(&e.xml(i)?.0.root), ooxml::word(words_of(h).0));
            f.walk_mut(&mut |e| match e.local() {
                "cNvPr" => {
                    e.set_attr("id", &n.to_string());
                    e.set_attr("name", &format!("{called} {n}"));
                }
                "rPr" | "endParaRPr" if e.attr("lang").is_some() => e.set_attr("lang", &lang),
                _ => {}
            });
            let mut s = String::new();
            f.write(&mut s);
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let pp = x.0.root.prefix().to_string();
            let f = x.0.from_text(&with_prefixes(&s, &pp, &pa));
            let id = f.id;
            let t = tree_mut(&mut x.0.root).ok_or("diapositiva sin formas")?;
            let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.is("extLst"))).unwrap_or(t.children.len());
            // The title goes first: it is what is read and gone to first.
            let k = if h == Holder::Title { t.children.iter().position(|h| matches!(h, Child::E(f) if !f.is("nvGrpSpPr") && !f.is("grpSpPr"))).unwrap_or(k) } else { k };
            t.children.insert(k, Child::E(f));
            Ok(id)
        })
    }
    /// Takes the title, the date… out of a master or a layout.
    pub fn remove_holder(&mut self, i: usize, h: Holder) -> R<()> {
        self.holder_info(i)?;
        let ids: Vec<u32> = there(&self.xml(i)?.0.root).into_iter().filter(|p| h.is(&p.1)).map(|p| p.0).collect();
        if ids.is_empty() {
            return Err("no existe ese marcador".into());
        }
        // Not from inside of a group: they are never in one.
        self.take_out(i, &ids)
    }
    /// A layout with a title and what the master has at its foot, and nothing else, in the master of
    /// `i` (one of its layouts, or itself). Returns the new one.
    pub fn new_layout(&mut self, i: usize) -> R<usize> {
        let info = self.holder_info(i)?;
        let master = MASTER + info.master;
        self.synchronize();
        self.q.refresh();
        let siblings: Vec<String> = self.state.infos.iter().filter(|x| x.class == Class::Layout && x.master == info.master).map(|x| x.name.clone()).collect();
        if siblings.len() >= MOST_LAYOUTS {
            return Err("ese patrón ya tiene demasiados diseños".into());
        }
        let base = tr("Diseño personalizado");
        let name = (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|n| !siblings.contains(n)).unwrap_or_default();
        let n = self.state.infos.len();
        let has: Vec<Holder> = Holder::OF_LAYOUT.into_iter().filter(|h| self.has_holder(master, *h)).collect();
        let r = self.group(|e| {
            e.make(None, |e| {
                let new = e.free_part("ppt/slideLayouts", "slideLayout", "xml");
                let text = format!("{}<p:sldLayout {NS} preserve=\"1\" userDrawn=\"1\">{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>", template::HEADER, template::tree(&ooxml::tree::escape(&name), ""));
                e.q.set(&new, text.into_bytes());
                e.added.push((new.clone(), CT_LAYOUT.into()));
                let part = e.state.infos[info.master].part.clone();
                let mut rels = empty_rels();
                add_rel(&mut rels, dir_of(&new), "slideMaster", &part, false);
                e.q.set(&rels_path(&new), rels.write());
                e.add_layout(MasterInfo { part: new, name: name.clone(), class: Class::Layout, master: info.master })
            })?;
            for h in &has {
                e.insert_holder(MASTER + n, *h)?;
            }
            Ok(())
        });
        self.designs_changed();
        r.map(|_| MASTER + n)
    }
}
/// The same XML with the prefixes of another document.
fn with_prefixes(s: &str, pp: &str, pa: &str) -> String {
    let to = |p: &str| if p.is_empty() { String::new() } else { format!("{p}:") };
    let (pp, pa) = (to(pp), to(pa));
    s.replace("<p:", &format!("<{pp}")).replace("</p:", &format!("</{pp}")).replace("<a:", &format!("<{pa}")).replace("</a:", &format!("</{pa}"))
}
fn tr(s: &'static str) -> &'static str {
    crate::TRANSLATE.get().map_or(s, |t| t(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout_named(e: &Editor, name: &str) -> usize {
        MASTER + e.masters().iter().position(|m| m.name == name).unwrap()
    }
    fn kinds(e: &mut Editor, i: usize) -> Vec<String> {
        e.draw(i, &mut Fonts::default()).unwrap().1.iter().filter_map(|f| f.placeholder.clone()).collect()
    }
    /// A layout made here, with a picture and a chart, gives them to the slides, and is kept.
    #[test]
    fn a_layout_from_nothing() {
        let mut e = Editor::blank();
        e.ensure_masters();
        let before = e.masters().len();
        let one = e.new_layout(MASTER + 3).unwrap();
        assert_eq!(e.masters()[one - MASTER].name, "Diseño personalizado");
        assert_eq!(kinds(&mut e, one), ["title", "dt", "ftr", "sldNum"]);
        // With the place that the master gives them.
        let at = |e: &mut Editor, i: usize| e.draw(i, &mut Fonts::default()).unwrap().1.iter().filter(|f| f.placeholder.as_deref() != Some("body")).map(|f| f.bbox).collect::<Vec<_>>();
        assert_eq!(at(&mut e, one), at(&mut e, MASTER));
        e.insert_holder(one, Holder::Picture).unwrap();
        e.insert_holder(one, Holder::Chart).unwrap();
        e.insert_holder(one, Holder::Content).unwrap();
        assert!(e.insert_holder(one, Holder::Title).is_err() && e.insert_holder(MASTER, Holder::Picture).is_err());
        let k = e.layouts().iter().position(|n| n == "Diseño personalizado").unwrap();
        let s = e.new_slide(Some(0), k).unwrap();
        assert_eq!(kinds(&mut e, s), ["title", "pic", "chart", "obj"]);
        let two = e.new_layout(one).unwrap();
        assert_eq!(e.masters()[two - MASTER].name, "Diseño personalizado 2");
        // Saved and opened again.
        let mut r = Editor::new(e.bytes().unwrap()).unwrap();
        r.ensure_masters();
        assert_eq!(r.masters().len(), before + 2);
        let i = layout_named(&r, "Diseño personalizado");
        assert_eq!(kinds(&mut r, i), ["title", "dt", "ftr", "sldNum", "pic", "chart", "obj"]);
        // In one step each.
        while e.undo(false) {}
        assert_eq!(e.masters().len(), before);
        let mut r = Editor::new(e.bytes().unwrap()).unwrap();
        r.ensure_masters();
        assert_eq!(r.masters().len(), before);
        while e.undo(true) {}
        assert_eq!(e.masters().len(), before + 2);
        assert!(Editor::new(e.bytes().unwrap()).is_ok());
    }
    /// What was taken away from a master or a layout comes back where it was in a new one.
    #[test]
    fn what_was_deleted_comes_back() {
        let mut e = Editor::blank();
        e.ensure_masters();
        for i in [MASTER, MASTER + 2] {
            let all = if i == MASTER { &Holder::OF_MASTER[..] } else { &Holder::OF_LAYOUT[..] };
            let shapes = |e: &mut Editor| {
                let mut v: Vec<(String, [i32; 4])> = e.draw(i, &mut Fonts::default()).unwrap().1.iter().filter_map(|f| Some((f.placeholder.clone()?, f.bbox.map(|v| v.round() as i32)))).collect();
                v.sort();
                v
            };
            let before = shapes(&mut e);
            for x in all {
                assert!(e.has_holder(i, *x), "{x:?}");
                e.remove_holder(i, *x).unwrap();
                assert!(!e.has_holder(i, *x), "{x:?}");
                e.insert_holder(i, *x).unwrap();
                assert_eq!(shapes(&mut e), before, "{x:?}");
            }
        }
        assert!(Editor::new(e.bytes().unwrap()).is_ok());
        // In a narrower page, inside of it.
        e.poner_tamano(720., 540.).unwrap();
        e.remove_holder(MASTER, Holder::Title).unwrap();
        let id = e.insert_holder(MASTER, Holder::Title).unwrap();
        let b = e.draw(MASTER, &mut Fonts::default()).unwrap().1.iter().find(|f| f.id == id).unwrap().bbox;
        assert_eq!(b.map(|v| v.round()), [50., 29., 621., 104.]);
    }
    /// With the master without a title, that of the layout has a place of its own.
    #[test]
    fn a_title_that_the_master_lacks() {
        let mut e = Editor::blank();
        e.ensure_masters();
        e.remove_holder(MASTER, Holder::Title).unwrap();
        let i = e.new_layout(MASTER).unwrap();
        assert!(!e.has_holder(i, Holder::Title));
        let id = e.insert_holder(i, Holder::Title).unwrap();
        let b = e.draw(i, &mut Fonts::default()).unwrap().1.iter().find(|f| f.id == id).unwrap().bbox;
        assert!(b[2] > 500. && b[3] > 50., "{b:?}");
    }
}
