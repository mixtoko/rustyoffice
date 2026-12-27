//! The cheapest cut of a picture in two, as the most that can flow from one side to the other
//! (Boykov and Kolmogorov, «An experimental comparison of min-cut/max-flow algorithms for energy
//! minimization in vision», 2004): two trees grow from both sides until they meet, what fits goes
//! through, and the branches it breaks look for another place in their tree.
use std::collections::VecDeque;

/// Of whole numbers, for what is left of each link to reach zero.
const SCALE: f32 = 256.;
const FREE: u8 = 0;
const SOURCE: u8 = 1;
const SINK: u8 = 2;
/// Who holds each pixel: one of its eight neighbours, or these.
const ROOT: u8 = 8;
const ORPHAN: u8 = 9;
const NOBODY: u8 = 10;

struct Net {
    /// Where the eight neighbours are; that of `7 - k` is opposite to `k`.
    to: [isize; 8],
    left: Vec<[i32; 8]>,
    /// What each pixel can still take from the source or, below zero, give to the sink.
    own: Vec<i32>,
    tree: Vec<u8>,
    held: Vec<u8>,
    /// How far its root was, and when that was known.
    far: Vec<u32>,
    when: Vec<u32>,
    now: u32,
    active: VecDeque<u32>,
    waits: Vec<bool>,
    orphans: VecDeque<u32>,
}
/// Which side each pixel is on: the first one is of those with `own` above zero.
pub(super) fn cut(own: &[f32], links: &[[f32; 4]], w: usize, h: usize) -> Vec<bool> {
    // One pixel around all, which nothing leads to.
    let (pw, n) = (w + 2, (w + 2) * (h + 2));
    let row = pw as isize;
    let mut g = Net {
        to: [-row - 1, -row, -row + 1, -1, 1, row - 1, row, row + 1],
        left: vec![[0; 8]; n],
        own: vec![0; n],
        tree: vec![FREE; n],
        held: vec![NOBODY; n],
        far: vec![0; n],
        when: vec![0; n],
        now: 0,
        active: VecDeque::new(),
        waits: vec![false; n],
        orphans: VecDeque::new(),
    };
    for y in 0..h {
        for x in 0..w {
            let (i, p) = (y * w + x, (y + 1) * pw + x + 1);
            let v = (own[i] * SCALE) as i32;
            g.own[p] = v;
            for (k, l) in links[i].iter().enumerate() {
                let (d, c) = (4 + k, (l * SCALE) as i32);
                g.left[p][d] = c;
                if c > 0 {
                    g.left[(p as isize + g.to[d]) as usize][7 - d] = c;
                }
            }
            if v != 0 {
                (g.tree[p], g.held[p], g.far[p]) = (if v > 0 { SOURCE } else { SINK }, ROOT, 1);
                g.wake(p);
            }
        }
    }
    g.run();
    (0..w * h).map(|i| g.tree[(i / w + 1) * pw + i % w + 1] == SOURCE).collect()
}
impl Net {
    fn at(&self, i: usize, d: u8) -> usize {
        (i as isize + self.to[d as usize & 7]) as usize
    }
    fn wake(&mut self, i: usize) {
        if !self.waits[i] {
            self.waits[i] = true;
            self.active.push_back(i as u32);
        }
    }
    fn run(&mut self) {
        let mut same = None;
        loop {
            let i = match same.take().filter(|i| self.tree[*i] != FREE) {
                Some(i) => i,
                None => {
                    let Some(i) = self.active.pop_front() else { return };
                    self.waits[i as usize] = false;
                    if self.tree[i as usize] == FREE {
                        continue;
                    }
                    i as usize
                }
            };
            let met = self.grow(i);
            self.now += 1;
            if let Some((a, d)) = met {
                same = Some(i);
                self.send(a, d);
                while let Some(o) = self.orphans.pop_front() {
                    self.adopt(o as usize);
                }
            }
        }
    }
    /// Takes the free pixels around. If it meets the other tree, the link from the source's to the sink's.
    fn grow(&mut self, i: usize) -> Option<(usize, u8)> {
        let mine = self.tree[i];
        for d in 0..8u8 {
            let j = self.at(i, d);
            let room = if mine == SOURCE { self.left[i][d as usize] } else { self.left[j][7 - d as usize] };
            if room == 0 {
                continue;
            }
            if self.tree[j] == FREE {
                (self.tree[j], self.held[j], self.when[j], self.far[j]) = (mine, 7 - d, self.when[i], self.far[i] + 1);
                self.wake(j);
            } else if self.tree[j] != mine {
                return Some(if mine == SOURCE { (i, d) } else { (j, 7 - d) });
            } else if self.when[j] <= self.when[i] && self.far[j] > self.far[i] {
                // A shorter way to its root.
                (self.held[j], self.when[j], self.far[j]) = (7 - d, self.when[i], self.far[i] + 1);
            }
        }
        None
    }
    /// All that fits from root to root through the link `d` of `a`.
    fn send(&mut self, a: usize, d: u8) {
        let b = self.at(a, d);
        let mut most = self.left[a][d as usize];
        let mut i = a;
        while self.held[i] != ROOT {
            let (k, j) = (self.held[i], self.at(i, self.held[i]));
            most = most.min(self.left[j][7 - k as usize]);
            i = j;
        }
        most = most.min(self.own[i]);
        i = b;
        while self.held[i] != ROOT {
            most = most.min(self.left[i][self.held[i] as usize]);
            i = self.at(i, self.held[i]);
        }
        most = most.min(-self.own[i]);
        self.left[a][d as usize] -= most;
        self.left[b][7 - d as usize] += most;
        i = a;
        while self.held[i] != ROOT {
            let k = self.held[i];
            let j = self.at(i, k);
            self.left[i][k as usize] += most;
            self.left[j][7 - k as usize] -= most;
            if self.left[j][7 - k as usize] == 0 {
                self.orphan(i);
            }
            i = j;
        }
        self.own[i] -= most;
        if self.own[i] == 0 {
            self.orphan(i);
        }
        i = b;
        while self.held[i] != ROOT {
            let k = self.held[i];
            let j = self.at(i, k);
            self.left[j][7 - k as usize] += most;
            self.left[i][k as usize] -= most;
            if self.left[i][k as usize] == 0 {
                self.orphan(i);
            }
            i = j;
        }
        self.own[i] += most;
        if self.own[i] == 0 {
            self.orphan(i);
        }
    }
    fn orphan(&mut self, i: usize) {
        self.held[i] = ORPHAN;
        self.orphans.push_front(i as u32);
    }
    /// How far the root of `j` is, if it has one.
    fn root(&mut self, j: usize) -> Option<u32> {
        let (mut k, mut d) = (j, 0u32);
        let end = loop {
            if self.when[k] == self.now {
                break d + self.far[k];
            }
            d += 1;
            match self.held[k] {
                ROOT => {
                    (self.when[k], self.far[k]) = (self.now, 1);
                    break d;
                }
                ORPHAN | NOBODY => return None,
                h => k = self.at(k, h),
            }
        };
        // Those on the way know it from now on.
        let (mut k, mut d) = (j, end);
        while self.when[k] != self.now {
            (self.when[k], self.far[k]) = (self.now, d);
            d -= 1;
            k = self.at(k, self.held[k]);
        }
        Some(end)
    }
    fn adopt(&mut self, i: usize) {
        let mine = self.tree[i];
        let room = |g: &Net, d: u8, j: usize| if mine == SOURCE { g.left[j][7 - d as usize] } else { g.left[i][d as usize] };
        let mut best = None;
        for d in 0..8u8 {
            let j = self.at(i, d);
            if self.tree[j] == mine && room(self, d, j) > 0 {
                if let Some(far) = self.root(j) {
                    if best.is_none_or(|(b, _)| far < b) {
                        best = Some((far, d));
                    }
                }
            }
        }
        if let Some((far, d)) = best {
            (self.held[i], self.when[i], self.far[i]) = (d, self.now, far + 1);
            return;
        }
        (self.tree[i], self.held[i]) = (FREE, NOBODY);
        for d in 0..8u8 {
            let j = self.at(i, d);
            if self.tree[j] != mine {
                continue;
            }
            if room(self, d, j) > 0 {
                self.wake(j);
            }
            if self.held[j] == 7 - d {
                self.held[j] = ORPHAN;
                self.orphans.push_back(j as u32);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// The cost of a cut, as it is counted by the flow.
    fn cost(kept: &[bool], own: &[f32], links: &[[f32; 4]], w: usize) -> i64 {
        let of = |v: f32| (v * SCALE) as i32 as i64;
        let mut c = 0;
        for i in 0..kept.len() {
            let v = of(own[i]);
            c += if kept[i] { (-v).max(0) } else { v.max(0) };
            for (k, d) in [1, w - 1, w, w + 1].into_iter().enumerate() {
                if links[i][k] > 0. && kept[i] != kept[i + d] {
                    c += of(links[i][k]);
                }
            }
        }
        c
    }
    /// Against all the cuts there are of a few pixels.
    #[test]
    fn no_cut_is_cheaper() {
        let mut s = 5u32;
        let mut any = || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 20) as f32 / 4096.
        };
        for _ in 0..300 {
            let (w, h) = (4, 3);
            let own: Vec<f32> = (0..12).map(|_| any() * 8. - 4.).collect();
            let links: Vec<[f32; 4]> = (0..12).map(|i| {
                let (x, y) = (i % w, i / w);
                [x + 1 < w, x > 0 && y + 1 < h, y + 1 < h, x + 1 < w && y + 1 < h].map(|t| if t { any() * 3. } else { 0. })
            }).collect();
            let found = cost(&cut(&own, &links, w, h), &own, &links, w);
            let least = (0..1u32 << 12).map(|m| cost(&std::array::from_fn::<bool, 12, _>(|i| m >> i & 1 == 1), &own, &links, w)).min();
            assert_eq!(Some(found), least);
        }
    }
}
