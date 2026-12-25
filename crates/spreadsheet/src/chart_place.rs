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

/// The elements of an anchor that say which charts are there, in the order of `members`. In a group,
/// the members are the same that were read: those of one of that size.
pub(crate) fn chart_elems(e: &Elem, h: &Sheet, o: &Object, members: &[Option<usize>]) -> Vec<Option<u32>> {
    let first = |e: &Elem| {
        let mut found = None;
        e.walk(&mut |x| if x.is("chart") && found.is_none() { found = Some(x.id) });
        found
    };
    if members.iter().all(Option::is_none) {
        return vec![first(e); members.len()];
    }
    let Some(g) = crate::equations::held(e, |x| x.is("grpSp")) else { return vec![None; members.len()] };
    let [_, _, w, t] = crate::objects::bbox(h, &o.anchor);
    let node = g.to_node();
    let all = ooxml::smartart::members(&node, (w as f32, t as f32), false);
    let mut charts = std::collections::HashMap::new();
    g.walk(&mut |x| {
        if x.is("graphicFrame") {
            charts.extend(first(x).map(|c| (x.id, c)));
        }
    });
    members.iter().map(|k| all.get((*k)?).filter(|m| m.1.is("graphicFrame")).and_then(|m| charts.get(&m.1.id).copied())).collect()
}
/// The same of only one.
pub(crate) fn chart_elem(e: &Elem, h: &Sheet, o: &Object, member: Option<usize>) -> Option<u32> {
    chart_elems(e, h, o, &[member]).pop().flatten()
}
