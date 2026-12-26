//! What a slide has, object by object, with its orders.
use ooxml::light_sort::LightSort as _;
use crate::edit::Editor;
use crate::ShapeView;
use layout::Page;
use ooxml::tree::Elem;
use render::{Command, Fonts};
use std::collections::HashMap;

/// Most letters of the text of an object looked at to tell which one it is.
const MAX_TEXT: usize = 4000;

/// Something of a slide that goes on its own. Those of a group are apart.
#[derive(Clone, Debug, Default)]
pub struct Object {
    /// Element of the slide tree, or 0 if it is part of nothing.
    pub id: u32,
    /// The groups it is in, from the nearest one.
    pub within: Vec<u32>,
    pub name: String,
    /// What it is: element and preset.
    pub kind: String,
    pub text: String,
    /// The part of its picture.
    pub picture: Option<String>,
    pub placeholder: Option<String>,
    pub bbox: [f32; 4],
    /// Clockwise.
    pub rotation: f32,
    pub cmds: Vec<Command>,
    /// Each paragraph of its text and its orders.
    pub paragraphs: Vec<(u32, (usize, usize))>,
}
impl Object {
    /// The orders of its text.
    pub(super) fn letters(&self) -> &[Command] {
        let (a, b) = self.span();
        &self.cmds[a..b]
    }
    fn span(&self) -> (usize, usize) {
        let a = self.paragraphs.iter().map(|p| p.1 .0).min().unwrap_or(0);
        let b = self.paragraphs.iter().map(|p| p.1 .1).max().unwrap_or(0).min(self.cmds.len());
        (a.min(b), b)
    }
    /// The others.
    pub(super) fn body(&self) -> Vec<Command> {
        let (a, b) = self.span();
        [&self.cmds[..a], &self.cmds[b..]].concat()
    }
    /// Takes out the paragraphs that are not seen.
    pub fn keep_paragraphs(&mut self, seen: &dyn Fn(u32) -> bool) {
        for (p, (a, b)) in &self.paragraphs {
            if !seen(*p) {
                if let Some(v) = self.cmds.get_mut(*a..*b) {
                    v.fill(Command::ScreenOnly(false));
                }
            }
        }
    }
}
/// A slide taken apart.
#[derive(Clone, Debug, Default)]
pub struct Side {
    pub width: f32,
    pub height: f32,
    /// Its background, and what comes from the master and the layout.
    pub back: Vec<Command>,
    /// From the bottom up.
    pub objects: Vec<Object>,
}
struct Told {
    name: String,
    kind: String,
    text: String,
    picture: Option<String>,
}
/// What the file says of an object.
fn told(e: &Elem) -> Told {
    let mut t = Told { name: String::new(), kind: e.local().to_string(), text: String::new(), picture: None };
    let (mut named, mut preset) = (false, None);
    e.walk(&mut |x| match x.local() {
        "cNvPr" if !named => {
            named = true;
            t.name = x.attr("name").unwrap_or_default();
        }
        "prstGeom" if preset.is_none() => preset = x.attr("prst"),
        "custGeom" if preset.is_none() => preset = Some("custom".into()),
        "graphicData" if preset.is_none() => preset = x.attr("uri"),
        "p" if !t.text.is_empty() => t.text.push('\n'),
        "t" if t.text.len() < MAX_TEXT => t.text += &x.text(),
        "blip" if t.picture.is_none() => t.picture = x.attr("embed").or_else(|| x.attr("link")),
        _ => {}
    });
    // One that says nothing has the shape of what it fills.
    let preset = preset.unwrap_or_else(|| "rect".into());
    t.kind = format!("{}:{preset}", t.kind);
    t.text = t.text.trim().to_string();
    t
}
impl Side {
    pub(super) fn orders(&self) -> usize {
        self.back.len() + self.objects.iter().map(|o| o.cmds.len()).sum::<usize>()
    }
    fn of(page: Page, shapes: &[ShapeView], mut told: HashMap<u32, Told>) -> Side {
        let total = page.commands.len();
        let of: HashMap<u32, usize> = shapes.iter().enumerate().map(|(n, s)| (s.id, n)).collect();
        // What each order belongs to: the innermost object, that is written over its group.
        let mut order: Vec<usize> = (0..shapes.len()).collect();
        order.light_sort_by_key(|n| std::cmp::Reverse(shapes[*n].commands.1.saturating_sub(shapes[*n].commands.0)));
        let mut owner = vec![usize::MAX; total];
        for n in order {
            let (a, b) = shapes[n].commands;
            let b = b.min(total);
            owner[a.min(b)..b].fill(n);
        }
        let mut side = Side { width: page.width, height: page.height, ..Default::default() };
        let mut last = usize::MAX;
        for (i, (c, o)) in page.commands.into_iter().zip(owner).enumerate() {
            // What the background opened is closed after everything.
            if o == usize::MAX && (side.objects.is_empty() || matches!(c, Command::EndClip)) {
                side.back.push(c);
                continue;
            }
            if o != last || side.objects.is_empty() {
                last = o;
                let mut x = Object::default();
                if let Some(s) = shapes.get(o) {
                    x = Object { id: s.id, bbox: s.bbox, rotation: s.rotation, placeholder: s.placeholder.clone(), ..x };
                    x.within = std::iter::successors(s.within, |g| shapes[*of.get(g)?].within).take(64).collect();
                    // The second part of a group is only what it draws.
                    if let Some(t) = told.remove(&s.id) {
                        (x.name, x.kind, x.text, x.picture) = (t.name, t.kind, t.text, t.picture);
                    }
                    if s.commands.0 == i && !s.group {
                        x.paragraphs = s.paragraphs.iter().map(|p| (p.0, (p.1 .0.saturating_sub(i), p.1 .1.saturating_sub(i)))).collect();
                    }
                }
                side.objects.push(x);
            }
            if let Some(x) = side.objects.last_mut() {
                x.cmds.push(c);
            }
        }
        for o in side.objects.iter_mut().filter(|o| o.id == 0) {
            // As big as what it draws.
            let b = render::sprite::bounds(&o.cmds).unwrap_or_default();
            o.bbox = [b[0], b[1], b[2] - b[0], b[3] - b[1]];
        }
        side
    }
}
impl Editor {
    /// Slide `i` taken apart, to go to another one or to come from it.
    pub fn morph_side(&mut self, i: usize, f: &mut Fonts) -> Result<Side, String> {
        let (page, shapes) = self.draw_every(i, f)?;
        let mut all: HashMap<u32, Told> = self.slide_root(i).map(|r| crate::animation::every_shape(r).into_iter().map(|e| (e.id, told(e))).collect()).unwrap_or_default();
        let pictures: std::collections::HashSet<String> = all.values().filter_map(|t| t.picture.clone()).collect();
        if !pictures.is_empty() {
            let parts = self.parts_of(i, &pictures);
            all.values_mut().for_each(|t| t.picture = t.picture.take().map(|p| parts.get(&p).cloned().unwrap_or(p)));
        }
        Ok(Side::of(page, &shapes, all))
    }
}
