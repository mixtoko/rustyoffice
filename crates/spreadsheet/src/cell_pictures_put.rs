//! A picture put as the content of a cell: what `xl/metadata.xml` and `xl/richData` need to say of it.
use crate::cell_pictures::CellPicture;
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::metadata::{self, graft};
use crate::Workbook;
use ooxml::parts::{add_part, add_parts, edit};
use ooxml::tree::{insert, Child, Elem, Tree};
use ooxml::{Error, Package};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const RICH: &str = "http://schemas.microsoft.com/office/spreadsheetml/2017/richdata";
const TYPE: &str = "<metadataType name=\"XLRICHVALUE\" minSupportedVersion=\"120000\" copy=\"1\" pasteAll=\"1\" pasteValues=\"1\" merge=\"1\" splitFirst=\"1\" rowColShift=\"1\" clearFormats=\"1\" clearComments=\"1\" assign=\"1\" coerce=\"1\"/>";
/// What each value of a picture is, in its order: which one it is, that it was put in its cell, and what it shows.
const KEYS: [(&str, &str); 3] = [("_rvRel:LocalImageIdentifier", "i"), ("CalcOrigin", "i"), ("Text", "s")];

fn broken() -> Error {
    Error::Corrupt("metadatos no válidos".into())
}
fn prefix(e: &Elem) -> String {
    Some(e.prefix()).filter(|p| !p.is_empty()).map(|p| format!("{p}:")).unwrap_or_default()
}
fn all<'a>(e: &'a Elem, name: &'a str) -> impl Iterator<Item = &'a Elem> {
    e.elems().filter(move |x| x.is(name))
}
/// Puts some more at the end of a list, which says how many it has. Returns the position of the first.
fn push(list: &mut Elem, more: Vec<Elem>) -> usize {
    let n = list.elems().count();
    list.set_attr("count", &(n + more.len()).to_string());
    list.children.extend(more.into_iter().map(Child::E));
    n
}
/// The part of that kind that the workbook has, or a new one.
fn part(q: &mut Package, workbook: &str, kind: &str, name: &str, root: &str, content: &str) -> Result<String, Error> {
    let short = kind.rsplit('/').next().unwrap_or(kind);
    if let Some(p) = q.relationships(workbook).values().find(|r| r.kind == short && !r.external).map(|r| r.target.clone()).filter(|p| q.exists(p)) {
        return Ok(p);
    }
    let name = std::iter::once(format!("{name}.xml")).chain((2..).map(|k| format!("{name}{k}.xml"))).find(|p| !q.exists(p)).unwrap_or_default();
    add_part(q, workbook, &name, format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{root}").into_bytes(), kind, content)?;
    q.refresh();
    Ok(name)
}
/// The `vm` of the first of some pictures that are added to the workbook; those of the others follow it.
fn add(q: &mut Package, workbook: &str, v: &[Arc<CellPicture>]) -> Result<u32, Error> {
    q.refresh();
    let new = "http://schemas.microsoft.com/office/2017/06/relationships";
    let links = part(q, workbook, "http://schemas.microsoft.com/office/2022/10/relationships/richValueRel", "xl/richData/richValueRel", "<richValueRels xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2022/richvaluerel\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"/>", "application/vnd.ms-excel.richvaluerel+xml")?;
    let shapes = part(q, workbook, &format!("{new}/rdRichValueStructure"), "xl/richData/rdrichvaluestructure", &format!("<rvStructures xmlns=\"{RICH}\" count=\"0\"/>"), "application/vnd.ms-excel.rdrichvaluestructure+xml")?;
    let values = part(q, workbook, &format!("{new}/rdRichValue"), "xl/richData/rdrichvalue", &format!("<rvData xmlns=\"{RICH}\" count=\"0\"/>"), "application/vnd.ms-excel.rdrichvalue+xml")?;
    let meta = part(q, workbook, "sheetMetadata", "xl/metadata", metadata::ROOT, metadata::CONTENT)?;
    let mut free = 1..;
    let mut media = vec![];
    for p in v {
        let (ext, content) = ooxml::cell_pictures::kind(&p.data).ok_or_else(broken)?;
        let name = free.by_ref().map(|k| format!("xl/media/image{k}.{ext}")).find(|p| !q.exists(p)).unwrap_or_default();
        media.push((name, p.data.to_vec(), "image", content));
    }
    let ids = add_parts(q, &links, media)?;
    let which = edit(q, &links, |a| {
        let first = all(&a.root, "rel").count();
        let name = format!("{}rel", prefix(&a.root));
        let uri = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let r = a.root.namespace(uri).filter(|p| !p.is_empty()).unwrap_or_else(|| {
            a.root.set_attr("xmlns:r", uri);
            "r".into()
        });
        for id in &ids {
            let mut e = a.new(&name);
            e.set_attr(&format!("{r}:id"), id);
            a.root.children.push(Child::E(e));
        }
        Ok(first)
    })?;
    let shape = edit(q, &shapes, |a| {
        let ours = |s: &Elem| s.attr("t").as_deref() == Some("_localImage") && s.elems().map(|k| (k.attr("n"), k.attr("t"))).eq(KEYS.iter().map(|k| (Some(k.0.into()), Some(k.1.into()))));
        if let Some(i) = all(&a.root, "s").position(ours) {
            return Ok(i);
        }
        let pre = prefix(&a.root);
        let keys: String = KEYS.iter().map(|k| format!("<k n=\"{}\" t=\"{}\"/>", k.0, k.1)).collect();
        let e = graft(a, &pre, &format!("<s t=\"_localImage\">{keys}</s>"))?;
        push(&mut a.root, vec![e]);
        Ok(all(&a.root, "s").count() - 1)
    })?;
    let value = edit(q, &values, |a| {
        let pre = prefix(&a.root);
        let first = all(&a.root, "rv").count();
        let mut new = vec![];
        for (k, p) in v.iter().enumerate() {
            let mut e = a.new(&format!("{pre}rv"));
            e.set_attr("s", &shape.to_string());
            for t in [(which + k).to_string(), "5".into(), p.description.clone()] {
                let mut v = a.new(&format!("{pre}v"));
                if t.starts_with(char::is_whitespace) || t.ends_with(char::is_whitespace) {
                    v.set_attr("xml:space", "preserve");
                }
                v.children.push(Child::T(t.into()));
                e.children.push(Child::E(v));
            }
            new.push(e);
        }
        push(&mut a.root, new);
        Ok(first)
    })?;
    edit(q, &meta, |a| {
        let pre = prefix(&a.root);
        const NAME: &str = "XLRICHVALUE";
        let place = a.root.child("metadataTypes").and_then(|t| all(t, "metadataType").position(|t| t.attr("name").as_deref() == Some(NAME)));
        let kind = match place {
            Some(i) => i,
            None => {
                let e = graft(a, &pre, TYPE)?;
                push(list(a, &pre, "metadataTypes")?, vec![e])
            }
        };
        let future = |e: &Elem| e.is("futureMetadata") && e.attr("name").as_deref() == Some(NAME);
        if !a.root.elems().any(future) {
            let e = graft(a, &pre, &format!("<futureMetadata name=\"{NAME}\" count=\"0\"/>"))?;
            insert(&mut a.root, e, metadata::ORDER);
        }
        let leads = (0..v.len()).map(|k| graft(a, &pre, &format!("<bk><extLst><ext uri=\"{{3e2802c4-a4d2-4d8b-9148-e3be6c30e623}}\"><xlrd:rvb xmlns:xlrd=\"{RICH}\" i=\"{}\"/></ext></extLst></bk>", value + k))).collect::<Result<_, _>>()?;
        let n = push(a.root.elems_mut().find(|e| future(e)).ok_or_else(broken)?, leads);
        let cells = (0..v.len()).map(|k| graft(a, &pre, &format!("<bk><rc t=\"{}\" v=\"{}\"/></bk>", kind + 1, n + k))).collect::<Result<_, _>>()?;
        Ok(push(list(a, &pre, "valueMetadata")?, cells) as u32 + 1)
    })
}
fn list<'a>(a: &'a mut Tree, pre: &str, name: &str) -> Result<&'a mut Elem, Error> {
    if a.root.child(name).is_none() {
        let l = a.new(&format!("{pre}{name}"));
        insert(&mut a.root, l, metadata::ORDER);
    }
    a.root.child_mut(name).ok_or_else(broken)
}

/// Where in the workbook the pictures that some cells bring are: there may be as many of them as cells.
#[derive(Default)]
pub(crate) struct Places(HashMap<*const CellPicture, u32>);
impl Places {
    /// What a cell has to have for that picture, one of those that were brought, to be its content.
    pub fn content(&self, p: &Arc<CellPicture>) -> Option<Content> {
        let vm = *self.0.get(&Arc::as_ptr(p))?;
        let error = crate::error_code("#VALUE!");
        Some(Content { shared: Some(crate::cell_pictures::mark(error as u64, vm)), ..Content::from_value(Value::Error(error)) })
    }
}
impl Editor {
    /// The workbook gets those pictures that it does not have. It has to be inside a [`Editor::whole`].
    pub(crate) fn bring_pictures<'a>(&mut self, l: &mut Workbook, v: impl Iterator<Item = &'a Arc<CellPicture>>) -> R<Places> {
        let mut o = Places::default();
        if self.is_csv() {
            return Ok(o);
        }
        // Each one a single time, in its order.
        let mut seen = HashSet::new();
        let v: Vec<_> = v.filter(|p| seen.insert(Arc::as_ptr(p))).collect();
        if v.is_empty() {
            return Ok(o);
        }
        // Of those of the workbook, only the bytes of the ones as long as some of these are looked at.
        let long: HashSet<usize> = v.iter().map(|p| p.data.len()).collect();
        let mut known: HashMap<Arc<CellPicture>, u32> = HashMap::new();
        for (k, p) in (1..).zip(l.pictures.iter()) {
            if let Some(p) = p.as_ref().filter(|p| long.contains(&p.data.len())) {
                known.entry(p.clone()).or_insert(k);
            }
        }
        // For each new one, those that are alike.
        let mut new: Vec<Arc<CellPicture>> = vec![];
        let mut which: HashMap<&CellPicture, usize> = HashMap::new();
        let mut waiting = vec![];
        for p in v {
            if let Some(vm) = known.get(p) {
                o.0.insert(Arc::as_ptr(p), *vm);
            } else if ooxml::cell_pictures::kind(&p.data).is_some() {
                let k = *which.entry(&**p).or_insert_with(|| {
                    new.push(p.clone());
                    new.len() - 1
                });
                waiting.push((Arc::as_ptr(p), k));
            }
        }
        if new.is_empty() {
            return Ok(o);
        }
        let vm = add(&mut self.package, &self.workbook_part, &new).map_err(|e| e.to_string())?;
        o.0.extend(waiting.into_iter().map(|(p, k)| (p, vm + k as u32)));
        let first = vm as usize - 1;
        let all = Arc::make_mut(&mut l.pictures);
        all.resize(all.len().max(first + new.len()), None);
        for (k, p) in new.into_iter().enumerate() {
            all[first + k] = Some(p);
        }
        Ok(o)
    }
}
