//! How many slides there are, what each one is called, its file and its author, in the fields that say it:
//! here and in LibreOffice they are worked out, but PowerPoint does not know them and shows the text that is
//! saved, which has to be the one of now.
use super::*;

/// What is saved for those that are not known here nor asked for: the folders of the file.
fn with_folders(kind: &str) -> bool {
    matches!(kind, "file" | "file1")
}
struct Now {
    count: usize,
    path: Option<String>,
    author: Option<String>,
}
impl Now {
    /// The text of a field in the slide `title`, or in a master if there is none.
    fn text(&self, kind: &str, title: Option<&str>) -> Option<String> {
        match kind {
            "slidecount" => Some(self.count.to_string()),
            "slidename" => title.map(String::from),
            "author" => self.author.clone(),
            k if crate::names::is_name(k) && !with_folders(k) => Some(crate::names::of_file(self.path.as_deref()?, k)),
            _ => None,
        }
        .filter(|t| !t.trim().is_empty())
    }
}
/// Puts them in a slide, or in a master or a layout. Whether any changed.
fn put_said(x: &mut Tree, now: &Now, number: i64) -> bool {
    let named = x.root.is("sld").then(|| crate::names::called(&x.root.to_node(), number));
    let mut changed = false;
    x.root.walk_mut(&mut |f| {
        if !f.is("fld") {
            return;
        }
        let Some(text) = f.attr("type").and_then(|k| now.text(&k, named.as_deref())) else { return };
        if let Some(t) = f.child_mut("t").filter(|t| t.text() != text) {
            t.children = vec![Child::T(ooxml::tree::escape(&text).into())];
            changed = true;
        }
    });
    changed
}

impl Editor {
    /// Leaves them in the package as they are now; `aside` gets what there was. Only in what has changed or is
    /// in another place, or everywhere if there are more or fewer slides, or the file or the author are others.
    pub(super) fn say_fields(&mut self, aside: &mut Vec<(String, Option<links::Change>)>) {
        let all = self.names_changed || self.num() != self.originals.len();
        let now = Now { count: self.num(), path: self.q.path.as_deref().map(String::from), author: self.q.author.clone() };
        let first = self.reader.first;
        let mut parts: Vec<(String, i64)> = self.state.slides.iter().enumerate().filter(|(i, d)| all || d.changed || d.fresh || self.originals.get(*i) != Some(&d.part)).map(|(i, d)| (d.part.clone(), first + i as i64)).collect();
        if all || self.state.generation > 0 {
            let of = |q: &mut Package, p: &str, kind: &str| q.relationships(p).into_values().filter(|r| r.kind == kind && !r.external).map(|r| r.target).collect::<Vec<_>>();
            for m in of(&mut self.q, &self.pres_part, "slideMaster") {
                parts.extend(of(&mut self.q, &m, "slideLayout").into_iter().chain([m]).map(|p| (p, first)));
            }
        }
        for (p, number) in parts {
            let Some(b) = self.q.part(&p).ok().filter(|b| std::str::from_utf8(b).is_ok_and(|x| x.contains("fld ") && ["slidecount", "slidename", "\"author\"", "\"file"].iter().any(|k| x.contains(k)))) else { continue };
            let Some(mut x) = Tree::read(&b).ok() else { continue };
            if !put_said(&mut x, &now, number) {
                continue;
            }
            let before = self.q.changes.get(&key(&p)).cloned();
            let name = before.as_ref().map_or_else(|| p.clone(), |c| c.0.clone());
            self.q.set(&name, x.write());
            aside.push((key(&p), before));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As many slides as nobody has, all with what has to be said again: twice as many take twice as long.
    #[test]
    fn thousands_of_slides() {
        let mut e = Editor::blank();
        e.set_path(Some("/x/Old.pptx"));
        let id = e.insert_text_box(0, [100., 300., 600., 50.]).unwrap();
        let mut body = 0;
        for f in [TextField::Count, TextField::File] {
            body = e.insert_field(0, id, body, BodyPos::default(), BodyPos::default(), f, &[]).unwrap().0;
        }
        while e.num() < 2000 {
            let v: Vec<usize> = (0..e.num().min(2000 - e.num())).collect();
            e.duplicate_slides(&v).unwrap();
        }
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        e.set_path(Some("/x/Old.pptx"));
        let mut time = |name: &str| {
            e.set_path(Some(name));
            let mut aside = vec![];
            let t = testdir::CpuTimer::start();
            e.say_fields(&mut aside);
            let took = t.elapsed();
            let n = aside.len();
            for (k, was) in aside {
                match was {
                    Some(c) => _ = e.q.changes.insert(k, c),
                    None => _ = e.q.changes.remove(&k),
                }
            }
            (n, took)
        };
        let (n, took) = time("/x/New.pptx");
        println!("{took:?}");
        assert_eq!(n, 2000);
        assert!(took.as_secs() < 10, "{took:?}");
    }
}
