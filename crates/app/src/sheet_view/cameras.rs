//! The live pictures of cells: what they show is drawn as on paper, with the lines of the grid if the sheet has them,
//! and stretched to fill their box. It is kept until those cells look different.
use super::*;
use spreadsheet::cameras::Camera;
use spreadsheet::Picture;

/// Pictures inside of pictures: from there on, a blank box.
const DEEPEST: usize = 3;
/// Cells drawn between two changes of the workbook, with all the pictures: past them, those of the file are seen.
const MOST_CELLS: usize = 1_000_000;
/// What a picture costs besides its cells.
const EACH: usize = 1000;
/// Pictures kept when many have been seen.
const MOST_KEPT: usize = 60;
/// As different as its two scales may be for the letters not to be stretched too.
const EVEN: f32 = 1.03;
/// Where a picture cannot show itself.
const BLANK: u32 = 0xF2F2F2;

/// What a camera shows.
struct Shot {
    of: (usize, Range),
    look: Option<u64>,
    /// In pixels of the sheet.
    size: (f32, f32),
    commands: Vec<Command>,
    /// The same as a picture, when it has to be turned, stretched or seen in other colours.
    still: Option<Arc<Vec<u8>>>,
}
#[derive(Default)]
pub(super) struct Cameras {
    /// By the sheet they are in and what they say; nothing if it cannot be shown. With the change of the workbook when
    /// it was looked at, and the last time it was drawn.
    shots: HashMap<(usize, String), (u64, u32, Option<Shot>)>,
    changes: u64,
    /// Cells drawn since the last change.
    drawn: usize,
    /// The cells being drawn, from the outside in.
    inside: Vec<(usize, Range)>,
    #[cfg(test)]
    pub times: usize,
}
impl Cameras {
    /// The cells may be others.
    pub fn changed(&mut self) {
        self.changes += 1;
        self.drawn = 0;
    }
}
/// What there is to do with one.
pub(super) enum Seen {
    Drawn,
    /// This picture is shown, as any other.
    Picture(Arc<Vec<u8>>),
}

impl SheetView {
    /// Draws what a camera shows, or says which picture is seen instead.
    pub(super) fn camera(&mut self, c: &Camera, p: &Picture, [x, y, w, h]: Rect, f: &mut Fonts, o: &mut Vec<Command>) -> Seen {
        let key = (self.idx, c.source.clone());
        let now = self.cameras.changes;
        if self.cameras.shots.get(&key).is_none_or(|s| s.0 != now) {
            let was = self.cameras.shots.remove(&key).and_then(|s| s.2);
            let shot = self.shoot(c, was, f);
            if self.cameras.shots.len() >= MOST_KEPT {
                let turn = self.turn;
                self.cameras.shots.retain(|_, s| turn.wrapping_sub(s.1) <= 2);
            }
            self.cameras.shots.insert(key.clone(), (now, 0, shot));
        }
        let turn = self.turn;
        let Some((_, last, shot)) = self.cameras.shots.get_mut(&key) else { return Seen::Picture(p.data.clone()) };
        *last = turn;
        // Its cells are not there any more, or they are too many: the last picture that was made.
        let Some(s) = shot else { return Seen::Picture(p.data.clone()) };
        let [l, t, r, b] = p.crop;
        let (fw, fh) = (w / (1. - l - r).max(0.01), h / (1. - t - b).max(0.01));
        let (kx, ky) = (fw / s.size.0, fh / s.size.1);
        let plain = p.turn == 0. && p.flip == (false, false) && p.look.is_plain();
        if plain && kx / ky < EVEN && ky / kx < EVEN {
            // The lines around its cells go half outside.
            let [l1, t1, r1, b1] = p.crop.map(|c| if c == 0. { kx.max(1.) } else { 0. });
            o.push(Command::Clip { x: x - l1, y: y - t1, w: w + l1 + r1, h: h + t1 + b1 });
            let (dx, dy) = (x - l * fw, y - t * fh);
            o.extend(s.commands.iter().map(|c| fitted(c.clone(), (kx, ky), (dx, dy))));
            o.push(Command::EndClip);
            return Seen::Drawn;
        }
        if s.still.is_none() {
            s.still = as_picture(&s.commands, s.size).map(Arc::new);
        }
        Seen::Picture(s.still.clone().unwrap_or_else(|| p.data.clone()))
    }
    /// The cells of a camera, drawn if they do not look as they did.
    fn shoot(&mut self, c: &Camera, was: Option<Shot>, f: &mut Fonts) -> Option<Shot> {
        let of = self.workbook.seen_by(self.idx, c)?;
        let (w, h) = self.workbook.size_seen(of.0, of.1)?;
        let look = self.workbook.look_of_cells(of.0, of.1);
        if let Some(s) = was.filter(|s| s.of == of && look.is_some() && s.look == look) {
            return Some(s);
        }
        let size = (w as f32, h as f32);
        let blank = || vec![Command::Rect { x: 0., y: 0., w: size.0, h: size.1, color: BLANK }];
        // It may show itself, or one that shows it.
        if self.cameras.inside.contains(&of) || self.cameras.inside.len() >= DEEPEST {
            return Some(Shot { of, look: None, size, commands: blank(), still: None });
        }
        if self.cameras.drawn >= MOST_CELLS {
            return None;
        }
        self.cameras.drawn += EACH + self.workbook.sheets[of.0].in_range(of.1).take(MOST_CELLS).count();
        #[cfg(test)]
        {
            self.cameras.times += 1;
        }
        let mut v = SheetView::fresh(self.workbook.clone());
        v.edited = self.edited;
        v.cameras.inside = self.cameras.inside.iter().copied().chain([of]).collect();
        v.cameras.drawn = self.cameras.drawn;
        let commands = v.cells_alone(of.0, of.1, size, f);
        self.cameras.drawn = v.cameras.drawn;
        Some(Shot { of, look, size, commands, still: None })
    }
    /// Some cells of a sheet as on paper, from its corner and at the size they have.
    fn cells_alone(&mut self, i: usize, r: Range, size: (f32, f32), f: &mut Fonts) -> Vec<Command> {
        let Some(mut h) = self.workbook.sheets.get(i).cloned() else { return vec![] };
        self.idx = i;
        self.paper = true;
        {
            let h = Arc::make_mut(&mut h);
            let p = &mut h.print;
            (p.paper, p.margin, p.headings, p.centered, p.gridlines) = (size, [0.; 6], false, (false, false), h.gridlines);
        }
        self.workbook.sheets[i] = h.clone();
        let mut v = self.on_paper(&h, r, (None, None), 1., f).commands;
        render::for_paper(&mut v);
        v
    }
}
/// The cells as a PNG, with the lines around them.
fn as_picture(v: &[Command], (w, h): (f32, f32)) -> Option<Vec<u8>> {
    render::clear::png(v, [-0.5, -0.5, w + 1., h + 1.], &mut render::Painter::default())
}
/// A drawing order that much bigger, and then moved.
fn fitted(mut c: Command, (kx, ky): (f32, f32), (dx, dy): (f32, f32)) -> Command {
    let k = kx.min(ky);
    let p = |x: &mut f32, y: &mut f32| (*x, *y) = (*x * kx + dx, *y * ky + dy);
    match &mut c {
        Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } | Command::Clip { x, y, w, h } => {
            p(x, y);
            (*w, *h) = (*w * kx, *h * ky);
        }
        Command::Line { x0, y0, x1, y1, thickness, .. } => {
            p(x0, y0);
            p(x1, y1);
            *thickness *= k;
        }
        Command::Polygon { points, .. } => points.iter_mut().for_each(|q| p(&mut q.0, &mut q.1)),
        Command::Figure(g) => {
            g.transform(&|q| (q.0 * kx + dx, q.1 * ky + dy));
            if let Some(s) = &mut g.stroke {
                s.thickness *= k;
            }
        }
        Command::Text { x, y, size, .. } => {
            p(x, y);
            *size *= k;
        }
        Command::EndClip | Command::ScreenOnly(_) => {}
    }
    c
}

/// For those that are saved, and seen by who does not know them.
pub fn paint_for_others() {
    spreadsheet::cameras::paint_with(|l, i, r| {
        let (w, h) = l.size_seen(i, r)?;
        let mut v = SheetView::fresh(l.clone());
        v.cameras.inside = vec![(i, r)];
        let commands = v.cells_alone(i, r, (w as f32, h as f32), &mut Fonts::default());
        as_picture(&commands, (w as f32, h as f32))
    });
}

#[cfg(test)]
#[path = "cameras_tests.rs"]
mod tests;
