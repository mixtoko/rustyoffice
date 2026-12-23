//! New controls, and changing and removing the ones there are. As Excel writes them: a shape in
//! the VML drawing of the sheet and, in the sheets where they have it, a part of each one, its
//! place in the `controls` of the sheet and a copy in the drawing.
use crate::controls::{put, spot, Control, Kind, State};
use crate::controls_move::{set_corners, shape_id};
use crate::dump::{around, insert, ORDER};
use crate::edit::{err, Editor, R};
use crate::objects::point;
use crate::structure::{add_part, dangling, remove_part};
use crate::{Sheet, Workbook};
use ooxml::form_controls::{self as fc, group, well_formed};
use ooxml::parts::edit;
use ooxml::tree::{escape, Child, Elem, Tree};
use std::collections::HashMap;
use std::sync::Arc;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const VML_TYPE: &str = "application/vnd.openxmlformats-officedocument.vmlDrawing";
pub(crate) const CANNOT: &str = "Los controles de esta hoja no se pueden cambiar aquí";

/// The kinds that can be made here: not the buttons, which only run macros.
pub const KINDS: [Kind; 7] = [Kind::Check, Kind::Radio, Kind::Group, Kind::List, Kind::Drop, Kind::Spin, Kind::Scroll];

/// The corners of a control from its box in pixels of the sheet.
pub fn corners(h: &Sheet, [x, y, w, t]: [f64; 4]) -> [u32; 8] {
    let (x, y) = (x.max(0.), y.max(0.));
    let (a, b) = (point(h, x, y), point(h, x + w.max(8.), y + t.max(8.)));
    [a.col, a.dx as u32, a.row, a.dy as u32, b.col, b.dx as u32, b.row, b.dy as u32]
}
/// As its part calls each kind.
fn object_type(k: Kind) -> &'static str {
    match k {
        Kind::Check => "CheckBox",
        Kind::Edit => "EditBox",
        k => fc::word(k),
    }
}
fn part_xml(c: &Control) -> String {
    let more = match c.kind {
        Kind::Drop => " dropStyle=\"combo\"",
        Kind::List if c.multi => " selType=\"multi\"",
        _ => "",
    };
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<formControlPr xmlns=\"{X14}\" objectType=\"{}\"{more}/>", object_type(c.kind))
}
/// What the part of a control says.
fn part_attrs(c: &Control, e: &mut Elem) {
    let mut set = |k: &str, t: &str| if t.is_empty() { e.remove_attr(k) } else { e.set_attr(k, t) };
    let first = c.kind != Kind::Radio || c.order == 1;
    set("fmlaLink", if first { &c.link } else { "" });
    set("fmlaRange", &c.source);
    set("firstButton", if c.kind == Kind::Radio && first { "1" } else { "" });
    set("horiz", if c.horizontal() { "1" } else { "" });
    if matches!(c.kind, Kind::Check | Kind::Radio) {
        set("checked", if c.state == State::Off { "" } else { c.state.word() });
    }
    for (_, k, now, usual) in c.values() {
        set(k, if now == usual { "" } else { &now });
    }
}
/// What the shape of a control says. `news` are elements for what it did not say.
fn shape_says(c: &Control, old: Option<&Control>, e: &mut Elem, words: Option<Elem>, news: &mut Vec<Elem>) -> R<()> {
    if let Some(words) = words.filter(|_| old.is_none_or(|o| o.text != c.text)) {
        let t = e.child_mut("textbox").ok_or(CANNOT)?;
        t.children = vec![Child::E(words)];
    }
    let d = e.child_mut("ClientData").ok_or(CANNOT)?;
    let mut set = |k: &str, t: &str| put(d, k, t, news.pop());
    if old.is_none_or(|o| o.anchor != c.anchor) {
        set("Anchor", &c.anchor.map(|x| x.to_string()).join(", "));
    }
    let first = c.kind != Kind::Radio || c.order == 1;
    set("FmlaLink", if first { &c.link } else { "" });
    set("FmlaRange", &c.source);
    if matches!(c.kind, Kind::Check | Kind::Radio) {
        set("Checked", if c.state == State::Off { "" } else { c.state.code() });
    }
    for (k, _, now, usual) in c.values() {
        set(k, if now == usual { "" } else { &now });
    }
    // Marks without a text.
    for (k, on) in [("Horiz", c.horizontal()), ("FirstButton", c.kind == Kind::Radio && first)] {
        if on != d.child(k).is_some() {
            d.remove(k);
            if let Some(x) = news.pop().filter(|_| on) {
                d.children.push(Child::E(Elem::new(x.id, &format!("{}{k}", prefix(d)))));
            }
        }
    }
    Ok(())
}
pub(crate) fn prefix(e: &Elem) -> String {
    if e.prefix().is_empty() { String::new() } else { format!("{}:", e.prefix()) }
}

impl Editor {
    pub(crate) fn takes_controls(&self, l: &Workbook, i: usize) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda controles: guárdalo como Excel u ODS".into());
        }
        if l.sheets.get(i).ok_or("No existe esa hoja")?.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        Ok(())
    }
    /// Its cell and its list have to be some.
    fn control_says(&self, l: &Workbook, i: usize, c: &Control) -> R<()> {
        for f in [&c.link, &c.source] {
            if !f.is_empty() && f != "#REF!" && l.control_place(i, f).is_none() {
                return Err(format!("«{f}» no es una celda ni un rango"));
            }
        }
        if c.value[1] > c.value[2] {
            return Err("El mínimo es mayor que el máximo".into());
        }
        Ok(())
    }
    /// Puts a new control in the sheet, over the rest. Returns its place in the list.
    pub fn insert_control(&mut self, l: &mut Workbook, i: usize, mut c: Control) -> R<usize> {
        self.takes_controls(l, i)?;
        self.control_says(l, i, &c)?;
        if !KINDS.contains(&c.kind) || l.sheets[i].controls.len() >= fc::MAX {
            return Err("No se puede poner ese control".into());
        }
        self.whole(l, (i, spot(&c)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let sheet = s.parts[i].clone();
            let drawing = match s.control_drawing(l, i) {
                Some(d) => d,
                None => s.new_control_drawing(i)?,
            };
            let number = s.new_shape(i, &drawing, ("_x0000_t201", fc::SHAPE_TYPE), |id, z| fc::shape(&c, id, z))?;
            c.id = shape_id(&number.to_string());
            if !dangling(&mut s.package, &sheet, "ctrlProp").is_empty() {
                c.part = Some(s.list_control(i, &c, number)?);
            }
            let v = Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls);
            let (state, link) = (c.state, c.link.clone());
            v.push(c);
            let k = v.len() - 1;
            s.settle_controls(l, i, k, state, (!link.is_empty()).then_some(link))?;
            Ok(k)
        })
    }
    /// Puts a shape in the drawing `part` of sheet `i`, of a kind that goes with it if it is not
    /// there. `shape` makes it from its name and its place in the order. Returns its number.
    pub(crate) fn new_shape(&mut self, i: usize, drawing: &str, kind: (&str, &str), shape: impl FnOnce(&str, usize) -> String) -> R<u32> {
        // The place of the new one, which no other has.
        let mut a = Tree::read(&well_formed(self.package.part(&drawing).map_err(err)?)).map_err(|_| CANNOT)?;
        let mut n = 1024 * (i as u32 + 1);
        let mut z = 0;
        a.root.walk(&mut |e| {
            z += e.is("shape") as usize;
            if let Some(x) = e.attr("id").and_then(|v| v.strip_prefix("_x0000_s")?.parse::<u32>().ok()) {
                n = n.max(x);
            }
        });
        let number = n.checked_add(1).ok_or(CANNOT)?;
        if !a.root.elems().any(|e| e.is("shapetype") && e.attr("id").as_deref() == Some(kind.0)) {
            let t = a.from_text(kind.1);
            let at = a.root.children.iter().position(|h| matches!(h, Child::E(e) if e.is("shape"))).unwrap_or(a.root.children.len());
            a.root.children.insert(at, Child::E(t));
        }
        let mut e = a.from_text(&shape(&shape_id(&number.to_string()), z + 1));
        for (k, ns) in [("v", "urn:schemas-microsoft-com:vml"), ("o", "urn:schemas-microsoft-com:office:office"), ("x", "urn:schemas-microsoft-com:office:excel")] {
            if a.root.attr(&format!("xmlns:{k}")).as_deref() != Some(ns) {
                e.set_attr(&format!("xmlns:{k}"), ns);
            }
        }
        a.root.children.push(Child::E(e));
        self.package.set(&drawing, a.write());
        Ok(number)
    }
    /// Changes a control: its text, its cell, its list, its limits or its place.
    pub fn change_control(&mut self, l: &mut Workbook, i: usize, k: usize, c: &Control) -> R<()> {
        self.takes_controls(l, i)?;
        let old = l.sheets[i].controls.get(k).ok_or("ese control ya no está")?.clone();
        if old == *c {
            return Ok(());
        }
        self.control_says(l, i, c)?;
        self.whole(l, (i, spot(c)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let new = Control { kind: old.kind, id: old.id.clone(), part: old.part.clone(), ..c.clone() };
            let state = new.state;
            // Only a link that was changed goes to the others of its group.
            let link = (new.link != old.link).then(|| new.link.clone());
            Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls)[k] = new;
            s.settle_controls(l, i, k, state, link)
        })
    }
    /// Puts several with these corners.
    pub(crate) fn move_controls(&mut self, l: &mut Workbook, i: usize, to: &[(usize, [u32; 8])]) -> R<()> {
        self.takes_controls(l, i)?;
        if to.iter().any(|x| x.0 >= l.sheets[i].controls.len()) {
            return Err("ese control ya no está".into());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let v = Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls);
            to.iter().for_each(|(k, a)| v[*k].anchor = *a);
            group(v);
            let v = l.sheets[i].controls.clone();
            s.write_controls(l, i, &v, &to.iter().map(|x| x.0).collect::<Vec<_>>())
        })
    }
    /// After changing control `k`: which ones go together, and all of it to the file.
    fn settle_controls(&mut self, l: &mut Workbook, i: usize, k: usize, state: State, link: Option<String>) -> R<()> {
        let v = Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls);
        let own = v[k].kind == Kind::Radio;
        let before = v.clone();
        group(v);
        if own {
            let g = v[k].group;
            if let Some(f) = link {
                v.iter_mut().filter(|c| c.kind == Kind::Radio && c.group == g).for_each(|c| c.link.clone_from(&f));
            }
            // Only one of them is on.
            if state == State::On && before[k].state != State::On {
                v.iter_mut().filter(|c| c.kind == Kind::Radio && c.group == g).for_each(|c| c.state = State::Off);
            }
            v[k].state = state;
        }
        let v = l.sheets[i].controls.clone();
        self.write_controls(l, i, &v, &[k])
    }
    /// Writes some controls, and the option buttons, which may be in another group.
    pub(crate) fn write_controls(&mut self, l: &Workbook, i: usize, v: &[Control], some: &[usize]) -> R<()> {
        let drawing = self.control_drawing(l, i).ok_or(CANNOT)?;
        let all: Vec<(usize, &Control)> = v.iter().enumerate().filter(|(n, c)| some.contains(n) || c.kind == Kind::Radio).collect();
        let mut a = Tree::read(&well_formed(self.package.part(&drawing).map_err(err)?)).map_err(|_| CANNOT)?;
        let read: HashMap<String, Control> = fc::read(&mut self.package, &drawing, &Default::default(), None).map_err(err)?.into_iter().map(|c| (c.id.clone(), c)).collect();
        let mut found = 0;
        for (n, c) in &all {
            let words = a.from_text(&fc::text_box(&c.text));
            let mut news: Vec<Elem> = (0..12).map(|_| a.new("x:_")).collect();
            let mut same = a.root.elems_mut().filter(|e| e.is("shape") && !c.id.is_empty() && e.attr("id").as_deref() == Some(&c.id));
            let (Some(e), None) = (same.next(), same.next()) else {
                if some.contains(n) { return Err(CANNOT.into()) } else { continue }
            };
            found += 1;
            if c.kind == Kind::Object {
                if let Some(d) = e.child_mut("ClientData") {
                    put(d, "Anchor", &c.anchor.map(|x| x.to_string()).join(", "), news.pop());
                }
                continue;
            }
            shape_says(c, read.get(&c.id), e, Some(words), &mut news)?;
        }
        if found == 0 {
            return Err(CANNOT.into());
        }
        self.package.set(&drawing, a.write());
        for (_, c) in &all {
            let Some(p) = c.part.as_ref().filter(|p| c.kind != Kind::Object && self.package.exists(p)) else { continue };
            edit(&mut self.package, p, |a| {
                part_attrs(c, &mut a.root);
                Ok(())
            })
            .map_err(err)?;
        }
        let listed: HashMap<&str, [u32; 8]> = some.iter().map(|k| &v[*k]).filter(|c| c.part.is_some() || c.kind == Kind::Object).map(|c| (c.id.as_str(), c.anchor)).collect();
        if !listed.is_empty() {
            self.place_listed(i, &listed)?;
        }
        Ok(())
    }
    /// The corners of some controls, by their id, in the sheet and in its drawing.
    fn place_listed(&mut self, i: usize, to: &HashMap<&str, [u32; 8]>) -> R<()> {
        self.with_listed(i, |a| {
            a.root.walk_mut(&mut |e| {
                let at = if e.is("control") || e.is("oleObject") { e.attr("shapeId").and_then(|s| to.get(shape_id(&s).as_str())) } else { None };
                if let Some((x, at)) = e.elems_mut().find(|p| p.is("controlPr") || p.is("objectPr")).and_then(|p| p.child_mut("anchor")).zip(at) {
                    set_corners(x, at);
                }
            });
            Ok(())
        })?;
        for p in dangling(&mut self.package, &self.parts[i], "drawing") {
            edit(&mut self.package, &p, |a| {
                a.root.walk_mut(&mut |e| {
                    let at = if e.is("twoCellAnchor") { drawn_as(e).and_then(|id| to.get(id.as_str())) } else { None };
                    if let Some(at) = at {
                        set_corners(e, at);
                    }
                });
                Ok(())
            })
            .map_err(err)?;
        }
        Ok(())
    }
    pub(crate) fn with_listed(&mut self, i: usize, f: impl FnOnce(&mut Tree) -> R<()>) -> R<()> {
        let part = &self.parts[i];
        let s = crate::chunks::text(&self.package.part(part).map_err(err)?).map_err(err)?;
        let (n, r) = around(&s, |a, _| Ok(f(a)), |f, _, o| {
            o.push_str(f);
            Ok(())
        })
        .map_err(err)?;
        r?;
        self.package.set(part, n.into_bytes());
        Ok(())
    }
    /// The drawing where the notes and the controls go, for a sheet without one.
    pub(crate) fn new_control_drawing(&mut self, i: usize) -> R<String> {
        let q = &mut self.package;
        let p = (1..).map(|k| format!("xl/drawings/vmlDrawing{k}.vml")).find(|p| !q.exists(p)).unwrap_or_default();
        let b = format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{}\"/></o:shapelayout></xml>", i + 1);
        let id = add_part(q, &self.parts[i], &p, b.into_bytes(), "vmlDrawing", VML_TYPE).map_err(err)?;
        self.with_listed(i, |a| {
            let pre = prefix(&a.root);
            a.root.remove("legacyDrawing");
            let e = a.from_text(&format!("<{pre}legacyDrawing xmlns:r=\"{REL}\" r:id=\"{id}\"/>"));
            insert(&mut a.root, e, ORDER);
            Ok(())
        })?;
        Ok(p)
    }
    /// In a sheet whose controls have parts: the one of a new control, its line in the sheet and
    /// its copy in the drawing. Returns the part.
    fn list_control(&mut self, i: usize, c: &Control, number: u32) -> R<String> {
        let drawing = self.drawing_part(i)?;
        let q = &mut self.package;
        let part = (1..).map(|k| format!("xl/ctrlProps/ctrlProp{k}.xml")).find(|p| !q.exists(p)).unwrap_or_default();
        let id = add_part(q, &self.parts[i], &part, part_xml(c).into_bytes(), "ctrlProp", "application/vnd.ms-excel.controlproperties+xml").map_err(err)?;
        let ends = |x: &str| {
            let end = |t: &str| format!("<{x}{t}><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></{x}{t}>");
            end("from") + &end("to")
        };
        let name = format!("Control {number}");
        edit(q, &drawing, |a| {
            let mut e = a.from_text(&format!("<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\"><xdr:twoCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" editAs=\"oneCell\">{}<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{number}\" name=\"{name}\" hidden=\"1\"><a:extLst><a:ext uri=\"{{63B3BB69-23CF-44E3-9099-C40C66FF867C}}\"><a14:compatExt spid=\"{}\"/></a:ext></a:extLst></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr bwMode=\"auto\"><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></mc:Choice><mc:Fallback/></mc:AlternateContent>", ends("xdr:"), escape(&c.id)));
            e.walk_mut(&mut |e| if e.is("twoCellAnchor") { set_corners(e, &c.anchor) });
            a.root.children.push(Child::E(e));
            Ok(())
        })
        .map_err(err)?;
        self.with_listed(i, |a| {
            let pre = {
                let mut p = None;
                a.root.walk(&mut |e| if e.is("controls") && p.is_none() { p = Some(prefix(e)) });
                p.ok_or(CANNOT)?
            };
            let mut new = a.from_text(&format!("<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:x14=\"{X14}\" Requires=\"x14\"><{pre}control xmlns:r=\"{REL}\" shapeId=\"{number}\" r:id=\"{id}\" name=\"{name}\"><{pre}controlPr defaultSize=\"0\" autoFill=\"0\" autoLine=\"0\" autoPict=\"0\"><{pre}anchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" moveWithCells=\"1\">{}</{pre}anchor></{pre}controlPr></{pre}control></mc:Choice></mc:AlternateContent>", ends(&pre)));
            new.walk_mut(&mut |e| if e.is("anchor") { set_corners(e, &c.anchor) });
            let mut new = Some(new);
            a.root.walk_mut(&mut |e| {
                if e.is("controls") {
                    e.children.extend(new.take().map(Child::E));
                }
            });
            Ok(())
        })?;
        Ok(part)
    }
    pub fn remove_control(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<()> {
        self.takes_controls(l, i)?;
        let c = l.sheets[i].controls.get(k).ok_or("ese control ya no está")?.clone();
        self.whole(l, (i, spot(&c)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let drawing = s.control_drawing(l, i).ok_or(CANNOT)?;
            let mut a = Tree::read(&well_formed(s.package.part(&drawing).map_err(err)?)).map_err(|_| CANNOT)?;
            let mut shown = vec![];
            if c.kind == Kind::Object {
                let rels = s.package.relationships(&drawing);
                let shape = a.root.elems().find(|e| e.is("shape") && e.attr("id").as_deref() == Some(&c.id));
                let id = shape.and_then(|e| e.child("imagedata")?.attr("relid"));
                shown.extend(id.and_then(|i| rels.get(&i)).filter(|r| !r.external && r.kind == "image").map(|r| r.target.clone()));
            }
            let before = a.root.children.len();
            a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("shape") && e.attr("id").as_deref() == Some(&c.id)));
            if before != a.root.children.len() + 1 {
                return Err(CANNOT.into());
            }
            s.package.set(&drawing, a.write());
            // The copy that the drawing has of it: another one may get its number.
            for p in dangling(&mut s.package, &s.parts[i], "drawing") {
                let b = s.package.part(&p).map_err(err)?;
                if !b.windows(9).any(|w| w == b"compatExt") {
                    continue;
                }
                edit(&mut s.package, &p, |a| {
                    a.root.children.retain(|h| !matches!(h, Child::E(e) if holds(e, &|e| e.is("compatExt") && e.attr("spid").as_deref() == Some(&c.id))));
                    Ok(())
                })
                .map_err(err)?;
            }
            if c.kind == Kind::Object {
                s.unlist_object(i, &c, &drawing, shown)?;
            } else if let Some(p) = &c.part {
                let own = |e: &Elem| e.is("control") && e.attr("shapeId").map(|s| shape_id(&s)).as_deref() == Some(&c.id);
                s.with_listed(i, |a| {
                    drop_inside(&mut a.root, "controls", &|e| holds(e, &own));
                    // A list with nothing is not valid.
                    drop_inside(&mut a.root, "", &|e| (e.is("AlternateContent") || e.is("controls")) && empty_list(e));
                    Ok(())
                })?;
                let sheet = s.parts[i].clone();
                remove_part(&mut s.package, &sheet, p).map_err(err)?;
            }
            let v = Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls);
            v.remove(k);
            group(v);
            // The first of its group may be another one now.
            let v = l.sheets[i].controls.clone();
            if let Some(k) = v.iter().position(|c| c.kind == Kind::Radio) {
                s.write_controls(l, i, &v, &[k])?;
            }
            Ok(())
        })
    }
}
/// The shape that a `twoCellAnchor` is a copy of.
fn drawn_as(e: &Elem) -> Option<String> {
    let mut id = None;
    e.walk(&mut |x| {
        if x.is("compatExt") {
            id = x.attr("spid");
        }
    });
    id
}
pub(crate) fn holds(e: &Elem, f: &dyn Fn(&Elem) -> bool) -> bool {
    let mut any = false;
    e.walk(&mut |x| any |= f(x));
    any
}
/// A list of controls without any, or what wraps it.
fn empty_list(e: &Elem) -> bool {
    holds(e, &|x| x.is("controls")) && !holds(e, &|x| x.is("control"))
}
/// Removes the children of `parent` (or of the root, without a name) that say so.
pub(crate) fn drop_inside(root: &mut Elem, parent: &str, f: &dyn Fn(&Elem) -> bool) {
    if parent.is_empty() {
        return root.children.retain(|h| !matches!(h, Child::E(e) if f(e)));
    }
    root.walk_mut(&mut |e| {
        if e.is(parent) {
            e.children.retain(|h| !matches!(h, Child::E(e) if f(e)));
        }
    });
}

#[cfg(test)]
#[path = "controls_edit_tests.rs"]
mod tests;
