//! Floating objects one over another: they are laid out in the order of the text and drawn by
//! their depth.
use ooxml::light_sort::LightSort as _;
use super::DrawList;

/// Where a floating object starts in the lists of its page.
#[derive(Clone, Copy)]
pub(crate) struct Layer {
    pub behind: bool,
    pub depth: u32,
    pub cmds: usize,
    pub objects: usize,
}

fn arrange<T>(v: &mut Vec<T>, parts: &[(usize, (bool, u32))]) {
    if parts.windows(2).all(|p| p[0].1 <= p[1].1) {
        return;
    }
    let mut rest = std::mem::take(v);
    let mut chunks: Vec<((bool, u32), Vec<T>)> = parts.iter().rev().map(|(at, k)| (*k, rest.split_off((*at).min(rest.len())))).collect();
    chunks.reverse();
    // Those of the same depth stay in the order of the text.
    chunks.light_sort_by_key(|c| c.0);
    *v = rest;
    v.extend(chunks.into_iter().flat_map(|c| c.1));
}
/// Puts the drawings of a page in order, and what a click finds with them.
pub(crate) fn sort(layers: &[Layer], behind: &mut DrawList, in_front: &mut DrawList) {
    if layers.len() < 2 {
        return;
    }
    for (list, which) in [(&mut *behind, true), (&mut *in_front, false)] {
        let parts: Vec<_> = layers.iter().filter(|c| c.behind == which).map(|c| (c.cmds, (false, c.depth))).collect();
        arrange(&mut list.cmds, &parts);
    }
    let parts: Vec<_> = layers.iter().map(|c| (c.objects, (!c.behind, c.depth))).collect();
    arrange(&mut in_front.objects, &parts);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_by_depth() {
        let mut v = vec!["-", "a1", "a2", "b", "c1", "c2", "d"];
        arrange(&mut v, &[(1, (true, 5)), (3, (true, 2)), (4, (true, 5)), (6, (false, 9))]);
        assert_eq!(v, ["-", "d", "b", "a1", "a2", "c1", "c2"]);
    }
}
