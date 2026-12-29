//! Several objects of a sheet copied at once, to put them in the same sheet, in another one or in
//! another workbook.
use ooxml::light_sort::LightSort as _;
use crate::controls::{corners, Control, Kind};
use crate::edit::{Editor, R};
use crate::objects_many::{around, emu, frame_of, set_frame, Hold, Item, DML};
use crate::shape_copy::{Cells, LooseShape};
use crate::{Content, Range, Workbook};
use ooxml::signature_line::SignatureLine;
use ooxml::tree::Tree;

#[derive(Clone, Debug)]
enum What {
    Shape(LooseShape),
    Chart {
        /// Its part, for the workbook where its cells are, and how it is called there.
        part: Vec<u8>,
        name: Option<String>,
        /// The same with its data in it, for another one.
        alone: Vec<u8>,
        description: Option<String>,
    },
    Control(Control),
    /// A document inside of the sheet, and what it has.
    Embedded(Control, std::sync::Arc<Vec<u8>>),
}
#[derive(Clone, Debug)]
struct Piece {
    at: [f64; 4],
    hold: Hold,
    what: What,
}
/// What was copied, from the back to the front.
#[derive(Clone, Debug, Default)]
pub struct Copied {
    pieces: Vec<Piece>,
    /// How many could not be: slicers, and what is not known here.
    pub left_out: usize,
}
impl Copied {
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }
    /// Left, top, width and height of the whole.
    pub fn bbox(&self) -> [f64; 4] {
        around(self.pieces.iter().map(|p| p.at)).unwrap_or([0.; 4])
    }
}

impl Editor {
    /// Copies objects and controls of a sheet.
    pub fn copy_items(&mut self, l: &Workbook, i: usize, items: &[Item]) -> Copied {
        let mut out = Copied::default();
        let Some(h) = l.sheets.get(i) else { return out };
        let mut v = items.to_vec();
        v.light_sort();
        v.dedup();
        self.package.refresh();
        let part = self.drawing(i);
        let tree = part.as_ref().and_then(|d| Tree::read(&self.package.part(d).ok()?).ok());
        let with = tree.as_ref().map(|t| {
            let all: std::collections::HashSet<usize> = v.iter().filter_map(|x| Some(h.objects.get(x.object()?)?.n)).collect();
            t.root.elems().enumerate().filter(|e| all.contains(&e.0)).flat_map(|e| crate::shape_copy::ids(e.1)).collect()
        });
        let with = with.unwrap_or_default();
        let charts: Vec<usize> = v.iter().filter_map(|x| x.object()).filter(|k| matches!(h.objects.get(*k).map(|o| &o.content), Some(Content::Chart(_)))).collect();
        let mut parts = self.chart_sources(l, i, &charts);
        for x in v {
            let Some(at) = h.item_box(x) else { continue };
            let (hold, what) = match x {
                Item::Control(k) => {
                    let c = h.controls.get(k).cloned();
                    let what = match c {
                        Some(c) if c.kind == Kind::Object => self.embedded_data(l, i, k).filter(|_| c.picture.is_some()).map(|b| What::Embedded(c, b.into())),
                        c => c.map(What::Control),
                    };
                    (Hold::Cells, what)
                }
                Item::Object(k) => {
                    let o = &h.objects[k];
                    let what = match &o.content {
                        Content::Chart(g) => parts.remove(&k).and_then(|p| self.chart_bytes(l, p)).and_then(|(name, part)| {
                            let (alone, _) = ooxml::chart::carry::detached(Some(&part), &l.drawn_chart(g, i), &l.styles.theme).ok()?;
                            let named = tree.as_ref().and_then(|t| t.root.elems().nth(o.n)).and_then(|e| crate::accessibility::labels(e)?.attr("descr"));
                            Some(What::Chart { part, name: Some(name), alone, description: named })
                        }),
                        Content::Slicer(_) | Content::Other(_) => None,
                        _ => tree.as_ref().zip(part.as_ref()).and_then(|(t, d)| self.loose_from(l, i, t, d, o.n, (at[2], at[3]), &with)).map(What::Shape),
                    };
                    (o.anchor.hold(), what)
                }
            };
            match what {
                Some(what) => out.pieces.push(Piece { at, hold, what }),
                None => out.left_out += 1,
            }
        }
        out
    }
    /// Those shapes and pictures together, as one group, for the other programs of the suite.
    /// `None` if something of it cannot go so.
    pub fn loose_group(&mut self, l: &Workbook, i: usize, items: &[Item]) -> Option<LooseShape> {
        let v = self.copy_items(l, i, items);
        if v.left_out > 0 {
            return None;
        }
        let [x, y, w, h] = v.bbox();
        let mut t = Tree::read(format!("<x xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"/>").as_bytes()).ok()?;
        let [ew, eh] = [w, h].map(emu);
        let mut g = t.from_text(&format!("<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id=\"1\" name=\"\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{ew}\" cy=\"{eh}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{ew}\" cy=\"{eh}\"/></a:xfrm></xdr:grpSpPr></xdr:grpSp>"));
        let mut references: Vec<(String, crate::shape_copy::Reference)> = vec![];
        // What the lines are glued to, by the number it had: those of a group stay in it as they were.
        let mut new = std::collections::HashMap::new();
        let first = v.pieces.len() + 2;
        for (k, p) in v.pieces.into_iter().enumerate() {
            let What::Shape(s) = p.what else { return None };
            let mut e = t.from_foreign(&s.xml)?;
            let id = (k + 2).to_string();
            new.extend(crate::joints::number(&e).map(|was| (was.to_string(), id.clone())));
            e.child_mut(["sp", "cxnSp", "pic", "grpSp"].iter().find(|n| e.is(n)).map(|n| match *n {
                "sp" => "nvSpPr",
                "cxnSp" => "nvCxnSpPr",
                "pic" => "nvPicPr",
                _ => "nvGrpSpPr",
            })?)?.child_mut("cNvPr")?.set_attr("id", &id);
            set_frame(frame_of(&mut t, &mut e)?, [p.at[0] - x, p.at[1] - y, p.at[2], p.at[3]])?;
            g.children.push(ooxml::tree::Child::E(e));
            // They are all of the same drawing: the same name is the same thing.
            for r in s.references {
                if references.iter().all(|x| x.0 != r.0) {
                    references.push(r);
                }
            }
        }
        // The members of the groups had numbers that may be those just given.
        let mut next = first;
        for e in g.elems_mut().filter(|e| e.is("grpSp")).flat_map(|e| e.elems_mut()) {
            e.walk_mut(&mut |e| if e.is("cNvPr") {
                if let Some(was) = e.attr("id") {
                    new.entry(was).or_insert_with(|| next.to_string());
                }
                e.set_attr("id", &next.to_string());
                next += 1;
            });
        }
        g.walk_mut(&mut |e| if e.is("stCxn") || e.is("endCxn") {
            if let Some(id) = e.attr("id").and_then(|id| new.get(&id)) {
                e.set_attr("id", id);
            }
        });
        let mut xml = String::new();
        g.write(&mut xml);
        Some(LooseShape { xml, references, size: (w, h) }).filter(LooseShape::is_sound)
    }
    /// Puts what was copied with its corner there, in pixels of the sheet. `here`: it is of this
    /// workbook, and its charts go on reading the same cells; the data of the others goes to a new
    /// sheet, `name` or something like it. One step. Returns what they are now.
    pub fn paste_items(&mut self, l: &mut Workbook, i: usize, to: (f64, f64), v: &Copied, here: bool, name: &str) -> R<Vec<Item>> {
        if v.is_empty() {
            return Err("Este objeto no se puede copiar".into());
        }
        let [x0, y0, ..] = v.bbox();
        let place = |b: [f64; 4]| [b[0] - x0 + to.0.max(0.), b[1] - y0 + to.1.max(0.), b[2], b[3]];
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                let mut out = vec![];
                let (mut moved, mut held) = (vec![], [vec![], vec![], vec![]]);
                let mut rest = &v.pieces[..];
                while let Some(p) = rest.first() {
                    let n = rest.iter().take_while(|p| matches!(p.what, What::Shape(_))).count();
                    if n > 0 {
                        // Those that go together change the drawing once.
                        let some: Vec<(&LooseShape, [f64; 4], Hold)> = rest[..n].iter().filter_map(|p| if let What::Shape(x) = &p.what { Some((x, place(p.at), p.hold)) } else { None }).collect();
                        out.extend(s.paste_shapes(l, i, &some, if here { Cells::Here(name) } else { Cells::Apart(name) })?.into_iter().map(Item::Object));
                        rest = &rest[n..];
                        continue;
                    }
                    // And the charts that go on reading here.
                    if let (true, What::Chart { .. }) = (here, &p.what) {
                        let n = rest.iter().take_while(|p| matches!(p.what, What::Chart { .. })).count();
                        s.takes_charts(l, i)?;
                        let mut some = vec![];
                        for p in &rest[..n] {
                            let What::Chart { part, name: own, description, .. } = &p.what else { break };
                            // As it is now, if it is still there: rows may have gone in above its data.
                            let now = own.as_ref().and_then(|o| s.chart_now(l, o, part));
                            let Some(xml) = l.chart_that_reads_here(now.as_ref().unwrap_or(part)) else { break };
                            some.push(crate::objects::NewChart { at: crate::objects::corner((0, 0)), size: (p.at[2], p.at[3]), xml, description: description.as_deref() });
                        }
                        if !some.is_empty() {
                            let new = s.place_charts(l, i, Range::single(0, 0), some)?;
                            for (p, k) in rest.iter().zip(&new) {
                                moved.push((Item::Object(*k), place(p.at)));
                                held[p.hold as usize].push(*k);
                                out.push(Item::Object(*k));
                            }
                            rest = &rest[new.len()..];
                            continue;
                        }
                    }
                    rest = &rest[1..];
                    match &p.what {
                        What::Chart { alone, description, .. } => {
                            let k = s.paste_chart(l, i, (0, 0), (p.at[2], p.at[3]), alone, name, description.as_deref())?.0;
                            moved.push((Item::Object(k), place(p.at)));
                            held[p.hold as usize].push(k);
                            out.push(Item::Object(k));
                        }
                        What::Control(Control { signature: Some(line), .. }) => {
                            // Another one: a signature is for only one line.
                            let line = SignatureLine { id: SignatureLine::default().id, ..(**line).clone() };
                            out.push(Item::Control(s.insert_signature_line(l, i, place(p.at), &line)?));
                        }
                        What::Control(c) => {
                            let new = Control { anchor: corners(&l.sheets[i], place(p.at)), id: String::new(), part: None, ..c.clone() };
                            out.push(Item::Control(s.insert_control(l, i, new)?));
                        }
                        What::Embedded(c, b) => {
                            let picture = c.picture.as_ref().map(|p| p.to_vec()).unwrap_or_default();
                            out.push(Item::Control(s.insert_embedded(l, i, place(p.at), b.to_vec(), &c.text, picture)?));
                        }
                        What::Shape(_) => {}
                    }
                }
                if !moved.is_empty() {
                    s.place_items(l, i, &moved)?;
                }
                for (k, hold) in [Hold::Cells, Hold::Moves, Hold::Nothing].into_iter().enumerate() {
                    if hold != Hold::Moves && !held[k].is_empty() {
                        s.hold_items(l, i, &held[k], hold)?;
                    }
                }
                Ok(out)
            })
        })
    }
    /// Copies of some objects a bit lower and to the right, or `by` that much. Returns them, and
    /// how many could not be copied.
    pub fn duplicate_items(&mut self, l: &mut Workbook, i: usize, items: &[Item], by: (f64, f64)) -> R<(Vec<Item>, usize)> {
        let v = self.copy_items(l, i, items);
        let [x, y, ..] = v.bbox();
        let new = self.paste_items(l, i, (x + by.0, y + by.1), &v, true, "Datos del gráfico")?;
        Ok((new, v.left_out))
    }
}
