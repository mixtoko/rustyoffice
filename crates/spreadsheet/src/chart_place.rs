//! Where a chart is in its sheet: on its own, or inside a group.
use crate::{Content, Object, Sheet};
use ooxml::chart::Chart;
use ooxml::tree::Elem;
use std::sync::Arc;

/// The object that a chart is or, in a group, the one it is in and its place among all that it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChartAt {
    pub object: usize,
    pub member: Option<usize>,
}
impl From<usize> for ChartAt {
    fn from(object: usize) -> ChartAt {
        ChartAt { object, member: None }
    }
}

impl Sheet {
    /// All the charts, those inside groups too.
    pub fn charts(&self) -> impl Iterator<Item = (ChartAt, &Arc<Chart>)> {
        self.objects.iter().enumerate().flat_map(|(object, o)| {
            let (one, several) = match &o.content {
                Content::Chart(g) => (Some((ChartAt::from(object), g)), None),
                Content::Group(v) => (None, Some(v)),
                _ => (None, None),
            };
            let inside = several.into_iter().flat_map(|v| v.members.iter().enumerate());
            one.into_iter().chain(inside.filter_map(move |(k, m)| if let Content::Chart(g) = &m.1 { Some((ChartAt { object, member: Some(k) }, g)) } else { None }))
        })
    }
    pub fn chart(&self, at: impl Into<ChartAt>) -> Option<&Arc<Chart>> {
        let at = at.into();
        let c = match (&self.objects.get(at.object)?.content, at.member) {
            (Content::Group(v), Some(k)) => &v.members.get(k)?.1,
            (c, None) => c,
            _ => return None,
        };
        if let Content::Chart(g) = c { Some(g) } else { None }
    }
    /// The chart to change when an object is chosen: itself, or the only one of the group.
    pub fn only_chart(&self, object: usize) -> Option<ChartAt> {
        match &self.objects.get(object)?.content {
            Content::Chart(_) => Some(object.into()),
            Content::Group(v) => {
                let mut all = v.members.iter().enumerate().filter(|m| matches!(m.1 .1, Content::Chart(_)));
                let first = all.next()?.0;
                all.next().is_none().then_some(ChartAt { object, member: Some(first) })
            }
            _ => None,
        }
    }
    pub(crate) fn put_chart(&mut self, at: ChartAt, g: Arc<Chart>) {
        let Some(o) = self.objects.get_mut(at.object) else { return };
        match (&mut o.content, at.member) {
            (Content::Group(v), Some(k)) => {
                if let Some(m) = Arc::make_mut(v).members.get_mut(k) {
                    m.1 = Content::Chart(g);
                }
            }
            (c, None) => *c = Content::Chart(g),
            _ => {}
        }
    }
}

/// The element of an anchor that says which chart is there. In a group, the members are the same that
/// were read: those of one of that size.
pub(crate) fn chart_elem(e: &Elem, h: &Sheet, o: &Object, member: Option<usize>) -> Option<u32> {
    let e = match member {
        None => e,
        Some(k) => {
            let [_, _, w, t] = crate::objects::bbox(h, &o.anchor);
            let g = e.child("grpSp")?;
            let id = ooxml::smartart::members(&g.to_node(), (w as f32, t as f32), false).get(k).filter(|m| m.1.is("graphicFrame"))?.1.id;
            g.find(id)?
        }
    };
    let mut found = None;
    e.walk(&mut |x| if x.is("chart") && found.is_none() { found = Some(x.id) });
    found
}
