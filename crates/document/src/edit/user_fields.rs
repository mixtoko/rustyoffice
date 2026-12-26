//! What a document keeps under a name and shows in several places: its variables (the user fields
//! of OpenDocument) and the properties it makes up; and text that depends on a condition.
use super::*;
use crate::fields::{Custom, FieldData, LiveField};
use crate::merge::xml_fields;
use ooxml::condition::{Condition, Mark};
use ooxml::custom::{self, Kind, Property};

/// Longest text of a condition.
const MAX_TEXT: usize = 2000;

/// Where something with a name is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// `DOCVARIABLE`, `text:user-field-get`.
    Field,
    /// `DOCPROPERTY`, `text:user-defined`.
    Property,
}

fn quoted(n: &str) -> String {
    if n.chars().all(|c| c.is_alphanumeric() || c == '_') { n.into() } else { format!("\"{}\"", n.replace('\\', "\\\\").replace('"', "\\\"")) }
}

fn has_field(x: &Elem) -> bool {
    x.is("instrText") || x.is("fldSimple") || x.elems().any(has_field)
}

impl Editor {
    /// The variables and the properties of the document.
    pub fn custom_data(&mut self) -> Custom {
        self.parsed_parts();
        self.q.refresh();
        let part = self.part.clone();
        Custom::read(&mut self.q, &part)
    }
    /// Gives a value to a name, new or not, or removes it (`None`). The fields that show it change
    /// with it; those of a name that is removed keep their text.
    pub fn set_named(&mut self, sel: Selection, what: Named, name: &str, value: Option<&str>) -> R<Selection> {
        let name = custom::name(name);
        if name.is_empty() {
            return Err("el campo no tiene nombre".into());
        }
        let had = self.custom_data();
        // The one it had: it keeps its type, and its fields how they show it.
        let now = match what {
            Named::Field => custom::find(&had.variables, &name).map(|v| &v.value),
            Named::Property => had.properties.iter().find(|p| custom::same(&p.name, &name)).map(|p| &p.value),
        };
        if value.is_some() && now.map(String::as_str) == value {
            return Ok(sel);
        }
        let k = match what {
            Named::Field => self.settings_part()?,
            Named::Property => self.properties_part()?,
        };
        self.as_one(|e| {
            e.step(sel, false, |e| {
                match what {
                    Named::Field => e.put_variable(k, &name, value),
                    Named::Property => {
                        let old = had.properties.iter().find(|p| p.name.to_lowercase() == name.to_lowercase());
                        let new = value.and_then(|v| old.map_or_else(|| Property::new(&name, Kind::Text, v), |p| Some(p.with(v))));
                        e.put_property(k, &name, new.as_ref());
                    }
                }
                e.pending.all = true;
                Ok(sel)
            })?;
            if value.is_some() {
                e.show_named(sel, what, &name)?;
            }
            if what == Named::Field { e.work_out_sections(sel) } else { Ok(sel) }
        })
    }
    /// A field with what is kept under a name. With a value, it is kept first.
    pub fn insert_named(&mut self, sel: Selection, what: Named, name: &str, value: Option<&str>) -> R<Selection> {
        let name = custom::name(name);
        self.as_one(|e| {
            if value.is_some() {
                e.set_named(sel, what, &name, value)?;
            }
            let instr = format!("{} {}", if what == Named::Field { "DOCVARIABLE" } else { "DOCPROPERTY" }, quoted(&name));
            let lang = e.language_at(sel.1).unwrap_or_default();
            let d = FieldData { custom: e.custom_data().into(), ..e.doc.field_data.clone() };
            let shown = d.of(&instr, &lang).ok_or("no hay nada con ese nombre")?;
            // Without anything to show it could not be seen or removed.
            let shown = if shown.is_empty() { " ".into() } else { shown.replace('\n', " ") };
            e.insert_field_xml(sel, &instr, &shown)
        })
    }
    /// Changes the properties of the document, of any kind, and the fields that show them.
    pub fn change_properties(&mut self, sel: Selection, changes: &[custom::Change]) -> R<Selection> {
        if changes.is_empty() {
            return Ok(sel);
        }
        let k = self.properties_part()?;
        self.as_one(|e| {
            e.step(sel, false, |e| {
                for c in changes {
                    e.put_property(k, &c.name, c.to.as_ref());
                }
                e.pending.all = true;
                Ok(sel)
            })?;
            for c in changes.iter().filter(|c| c.to.is_some()) {
                e.show_named(sel, Named::Property, &c.name)?;
            }
            Ok(sel)
        })
    }
    fn properties_part(&mut self) -> R<usize> {
        self.q.refresh();
        let p = match custom::path(&mut self.q) {
            Some(p) => p,
            None => {
                self.q.set(custom::PART, custom::empty_xml().into_bytes());
                ooxml::parts::add_type(&mut self.q, custom::PART, custom::CONTENT_TYPE).map_err(err)?;
                ooxml::parts::add_relationship(&mut self.q, "", custom::PART, custom::REL).map_err(err)?;
                custom::PART.into()
            }
        };
        self.load_part(&p).ok_or_else(|| "no se pueden leer las propiedades".into())
    }
    fn put_property(&mut self, k: usize, name: &str, new: Option<&Property>) {
        let root = &self.others[k].tree.root;
        let id = root.id;
        let named = |x: &Elem| x.is("property") && x.attr("name").is_some_and(|n| n.to_lowercase() == name.to_lowercase());
        let at = root.children.iter().position(|h| matches!(h, Child::E(x) if named(x)));
        let number = |x: &Elem| x.attr("pid").and_then(|p| p.parse::<usize>().ok());
        let pid = match at.map(|i| &root.children[i]) {
            Some(Child::E(x)) => number(x),
            _ => None,
        };
        let pid = pid.unwrap_or_else(|| root.elems().filter_map(number).max().unwrap_or(1).min(1_000_000) + 1);
        let n = root.children.len();
        let new: Vec<Child> = new.map(|p| Child::E(self.tree.from_text(&p.to_xml(pid)))).into_iter().collect();
        if at.is_some() || !new.is_empty() {
            self.subst(id, at.unwrap_or(n), at.is_some() as usize, new);
        }
    }
    fn put_variable(&mut self, k: usize, name: &str, value: Option<&str>) {
        let root = &self.others[k].tree.root;
        let pre = root.prefix().to_string();
        let pre = if pre.is_empty() { pre } else { pre + ":" };
        let named = |x: &Elem| x.is("docVar") && x.attr("name").is_some_and(|n| n.to_lowercase() == name.to_lowercase());
        let vars = root.children.iter().position(|h| matches!(h, Child::E(x) if x.is("docVars")));
        let new = value.map(|v| {
            let v: String = v.chars().filter(|c| !c.is_control() || *c == '\n').take(custom::MAX_VALUE).collect();
            let mut x = self.tree.new(&format!("{pre}docVar"));
            x.set_attr(&format!("{pre}name"), name);
            x.set_attr(&format!("{pre}val"), &v);
            Child::E(x)
        });
        match vars.map(|i| &root.children[i]) {
            Some(Child::E(v)) => {
                let (id, n) = (v.id, v.children.len());
                let at = v.children.iter().position(|h| matches!(h, Child::E(x) if named(x)));
                if at.is_some() || new.is_some() {
                    self.subst(id, at.unwrap_or(n), at.is_some() as usize, new.into_iter().collect());
                }
            }
            _ => {
                let Some(new) = new else { return };
                let after = super::page_setup::AFTER_EVEN_AND_ODD;
                let after = &after[after.iter().position(|x| *x == "docVars").map_or(0, |i| i + 1)..];
                let (id, at) = (root.id, root.children.iter().position(|h| matches!(h, Child::E(x) if after.contains(&x.local()))).unwrap_or(root.children.len()));
                let mut v = self.tree.new(&format!("{pre}docVars"));
                v.children.push(new);
                self.subst(id, at, 0, vec![Child::E(v)]);
            }
        }
    }
    /// Puts the value of now in the fields of a name, for the programs that show what is saved,
    /// and in the conditions that only depend on what the document keeps.
    fn show_named(&mut self, sel: Selection, what: Named, name: &str) -> R<()> {
        let d = FieldData { custom: self.custom_data().into(), ..self.doc.field_data.clone() };
        let ours = |i: &str| match crate::fields::parse(i) {
            Some(LiveField::Variable { name: n, .. }) => what == Named::Field && custom::same(&n, name),
            Some(LiveField::Property(n)) => what == Named::Property && custom::same(&n, name),
            _ => false,
        };
        let mut v: Vec<u32> = vec![];
        let mut look = |root: &Elem| root.walk(&mut |x| if x.is("p") && self.order.contains_key(&x.id) && has_field(x) { v.push(x.id) });
        look(&self.tree.root);
        self.others.iter().for_each(|p| look(&p.tree.root));
        if v.is_empty() {
            return Ok(());
        }
        self.step(sel, false, |e| {
            for p in v {
                let lang = e.language_at(TextPos { p, i: 0 }).unwrap_or_default();
                e.refresh_fields(p, &mut 0, &mut |_, i| if ours(i) { d.of(i, &lang) } else { None })?;
                let (pp, k, mut x) = e.place(p)?;
                let mut changed = false;
                for f in xml_fields(&x) {
                    let (Some(mut c), Some(first)) = (f.field.condition, f.texts.first()) else { continue };
                    let (mut data, mut depends) = (false, false);
                    c.each_field(&mut |i| {
                        data |= crate::merge::parse_field(i).is_some();
                        depends |= ours(i);
                    });
                    if data || !depends {
                        continue;
                    }
                    c.refresh(&|i| d.of(i, &lang));
                    let t = c.evaluate(&|_| None);
                    for id in &f.texts {
                        if let Some(y) = x.find_mut(*id) {
                            set_t(y, if id == first { &t } else { "" });
                        }
                    }
                    changed = true;
                }
                if changed {
                    e.set_paragraph(pp, k, x);
                }
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// The condition at the cursor, and the place its text takes.
    pub fn condition_at(&self, at: TextPos) -> Option<(Selection, Condition)> {
        let v = self.merge_fields().into_iter().find(|f| f.p == at.p && f.a <= at.i && at.i <= f.b && f.field.condition.is_some())?;
        let pos = |i| TextPos { p: at.p, i };
        Some(((pos(v.a), pos(v.b)), *v.field.condition?))
    }
    /// Text that depends on a condition, in place of the selection. Until it is merged it shows
    /// the first of its texts, or the other one if there is none.
    pub fn insert_condition(&mut self, sel: Selection, c: &Condition) -> R<Selection> {
        use ooxml::condition::Part;
        let size: usize = [&c.left, &c.right, &c.yes, &c.no].into_iter().flatten().map(|p| if let Part::Text(t) = p { t.len() } else { 0 }).sum();
        if size > MAX_TEXT * 2 {
            return Err("el texto es demasiado largo".into());
        }
        let d = FieldData { custom: self.custom_data().into(), ..Default::default() };
        let mut data = false;
        c.each_field(&mut |i| data |= crate::merge::parse_field(i).is_some());
        let shown = if data {
            let as_it_is = Condition { op: Default::default(), left: vec![], right: vec![], ..c.clone() };
            let t = as_it_is.evaluate(&|_| None);
            if t.is_empty() { Condition { yes: c.no.clone(), ..as_it_is }.evaluate(&|_| None) } else { t }
        } else {
            c.evaluate(&|i| d.of(i, ""))
        };
        if shown.is_empty() && data {
            return Err("escribe el texto que tiene que salir".into());
        }
        let marks = c.marks(&shown);
        self.step(sel, false, |e| {
            e.put_field_runs(sel, |e, rpr| {
                let mut v = vec![];
                for m in marks {
                    let mut r = e.e("r", &[]);
                    r.children.extend(rpr.map(|p| Child::E(e.tree.copy(p))));
                    let mark = |e: &mut Self, k: &str| vec![Child::E(e.e("fldChar", &[("fldCharType", k)]))];
                    r.children.extend(match m {
                        Mark::Begin => mark(e, "begin"),
                        Mark::Separate => mark(e, "separate"),
                        Mark::End => mark(e, "end"),
                        Mark::Instruction(s) => {
                            let mut t = e.e("instrText", &[]);
                            t.set_text(&s);
                            t.set_attr("xml:space", "preserve");
                            vec![Child::E(t)]
                        }
                        // An empty one is where the text will go.
                        Mark::Text(s) if s.is_empty() => vec![Child::E(e.e("t", &[]))],
                        Mark::Text(s) => e.content(&s),
                    });
                    v.push(r);
                }
                v
            })
        })
    }
}

#[cfg(test)]
#[path = "user_fields_tests.rs"]
mod tests;
