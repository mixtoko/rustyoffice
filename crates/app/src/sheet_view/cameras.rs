//! The live pictures of cells: what they show is drawn as on paper, with the lines of the grid if the sheet has them,
//! and stretched to fill their box. It is kept until those cells look different.
use super::*;
use spreadsheet::cameras::Camera;
use spreadsheet::Picture;

/// Pictures inside of pictures: from there on, a blank box.
const DEEPEST: usize = 3;
/// What is drawn between two changes of the workbook with all the pictures, in cells: past it, those of the file are
/// seen.
const MOST_CELLS: usize = 1_000_000;
/// The same in a frame: what is left is for the next ones.
const MOST_NOW: usize = 100_000;
/// Drawing orders of the pictures in a frame: past them, they are seen as pictures.
const MOST_ORDERS: usize = 300_000;
/// Pixels of a picture that take as long as a cell.
const PIXELS: usize = 128;
/// Pixels for each one of the sheet, of what is seen on screen or kept in a file, and on paper.
const DETAIL: (f32, f32) = (2., 3.);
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
    /// The same as a picture, when it has to be turned, stretched or seen in other colours; nothing in it if it was
    /// too much.
    still: Option<Option<Arc<Vec<u8>>>>,
}
/// What has been done in a frame.
#[derive(Default)]
struct Frame {
    turn: u32,
    /// In cells.
    drawn: usize,
    /// Drawing orders of the pictures.
    orders: usize,
    /// Some picture has been made: one is, no matter how much it takes.
    made: bool,
}
impl Frame {
    fn has_time(&self, n: usize) -> bool {
        !self.made || self.drawn + n <= MOST_NOW
    }
}
#[derive(Default)]
pub(super) struct Cameras {
    /// By the sheet they are in and what they say; nothing if it cannot be shown. With the change of the workbook when
    /// it was looked at, and the last time it was drawn.
    shots: HashMap<(usize, String), (u64, u32, Option<Shot>)>,
    changes: u64,
    /// What has been drawn since the last change, in cells.
    drawn: usize,
    now: Frame,
    /// What can be drawn, if it is part of something else.
    most: Option<usize>,
    /// Only some cells are drawn, with the lines that the sheet shows.
    pub alone: bool,
    /// What the rules of each sheet have looked up, for all that is drawn of it.
    lookups: HashMap<usize, spreadsheet::eval::Cache>,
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
        self.now = Frame::default();
        self.lookups.clear();
    }
    /// What can still be drawn now.
    fn left(&self) -> usize {
        self.most.unwrap_or(MOST_CELLS).saturating_sub(self.drawn)
    }
    fn spend(&mut self, n: usize) {
        self.drawn += n;
        self.now.drawn += n;
    }
}
/// There is no time for it in this frame.
struct Later;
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
        if self.cameras.now.turn != self.turn {
            // After a frame with nothing to do, what comes next is another part of the sheet.
            if self.cameras.now.drawn == 0 && self.cameras.most.is_none() {
                self.cameras.drawn = 0;
            }
            self.cameras.now = Frame { turn: self.turn, ..Default::default() };
        }
        if self.cameras.shots.get(&key).is_none_or(|s| s.0 != now) {
            let mut was = self.cameras.shots.remove(&key).and_then(|s| s.2);
            let (at, shot) = match self.shoot(c, &mut was, f) {
                Ok(s) => (now, s),
                // Meanwhile, as it was.
                Err(Later) => {
                    self.partial = true;
                    (now.wrapping_sub(1), was)
                }
            };
            if self.cameras.shots.len() >= MOST_KEPT {
                let turn = self.turn;
                self.cameras.shots.retain(|_, s| turn.wrapping_sub(s.1) <= 2);
            }
            self.cameras.shots.insert(key.clone(), (at, 0, shot));
        }
        let (rest, detail) = (self.cameras.left(), if self.paper && self.cameras.inside.is_empty() { DETAIL.1 } else { DETAIL.0 });
        let hurry = self.hurry();
        let turn = self.turn;
        let Some((_, last, shot)) = self.cameras.shots.get_mut(&key) else { return Seen::Picture(p.data.clone()) };
        *last = turn;
        // Its cells are not there any more, or they are too many: the last picture that was made.
        let Some(s) = shot else { return Seen::Picture(p.data.clone()) };
        let [l, t, r, b] = p.crop;
        let (fw, fh) = (w / (1. - l - r).max(0.01), h / (1. - t - b).max(0.01));
        let (kx, ky) = (fw / s.size.0, fh / s.size.1);
        let plain = p.turn == 0. && p.flip == (false, false) && p.look.is_plain();
        let orders = self.cameras.now.orders.saturating_add(s.commands.len());
        if plain && kx / ky < EVEN && ky / kx < EVEN && orders <= MOST_ORDERS {
            self.cameras.now.orders = orders;
            // The lines around its cells go half outside.
            let [l1, t1, r1, b1] = p.crop.map(|c| if c == 0. { kx.max(1.) } else { 0. });
            o.push(Command::Clip { x: x - l1, y: y - t1, w: w + l1 + r1, h: h + t1 + b1 });
            let (dx, dy) = (x - l * fw, y - t * fh);
            o.extend(s.commands.iter().map(|c| fitted(c.clone(), (kx, ky), (dx, dy))));
            o.push(Command::EndClip);
            return Seen::Drawn;
        }
        if s.still.is_none() {
            let n = cost_of_picture(s.size, detail).saturating_add(s.commands.len() / 4);
            if n <= rest && hurry && !self.cameras.now.has_time(n) {
                self.partial = true;
            } else if n > rest {
                s.still = Some(None);
            } else {
                s.still = Some(as_picture(&s.commands, s.size, detail, &mut render::Painter::default()).map(Arc::new));
                self.cameras.drawn += n;
                self.cameras.now.drawn += n;
                self.cameras.now.made = true;
            }
        }
        Seen::Picture(s.still.clone().flatten().unwrap_or_else(|| p.data.clone()))
    }
    /// Whether what is left can be done in another frame.
    fn hurry(&self) -> bool {
        !self.paper && self.cameras.most.is_none()
    }
    /// The cells of a camera, drawn if they do not look as they did.
    fn shoot(&mut self, c: &Camera, was: &mut Option<Shot>, f: &mut Fonts) -> Result<Option<Shot>, Later> {
        let hurry = self.hurry();
        if hurry && self.cameras.now.drawn >= MOST_NOW && self.cameras.left() > 0 {
            return Err(Later);
        }
        let Some(of) = self.workbook.seen_by(self.idx, c) else { return Ok(None) };
        let Some((w, h)) = self.workbook.size_seen(of.0, of.1) else { return Ok(None) };
        let before = self.cameras.left();
        let mut left = before;
        let look = self.workbook.look_of_cells(of.0, of.1, &mut left);
        self.cameras.spend(before - left);
        if was.as_ref().is_some_and(|s| s.of == of && look.is_some() && s.look == look) {
            return Ok(was.take());
        }
        let size = (w as f32, h as f32);
        let blank = || vec![Command::Rect { x: 0., y: 0., w: size.0, h: size.1, color: BLANK }];
        // It may show itself, or one that shows it.
        if self.cameras.inside.contains(&of) || self.cameras.inside.len() >= DEEPEST {
            return Ok(Some(Shot { of, look: None, size, commands: blank(), still: None }));
        }
        let before = left;
        let enough = self.workbook.pay_for_cells(of.0, of.1, &mut left);
        if enough && hurry && !self.cameras.now.has_time(before - left) {
            return Err(Later);
        }
        self.cameras.spend(before - left);
        if !enough {
            return Ok(None);
        }
        self.cameras.now.made = true;
        #[cfg(test)]
        {
            self.cameras.times += 1;
        }
        let mut v = SheetView::fresh(self.workbook.clone());
        v.edited = self.edited;
        v.cameras.inside = self.cameras.inside.iter().copied().chain([of]).collect();
        // Those that it shows have to be in this frame too.
        v.cameras.most = Some(if hurry { left.min(MOST_NOW) } else { left });
        // What the rules here have looked up is good for them too.
        std::mem::swap(&mut v.cameras.lookups, &mut self.cameras.lookups);
        v.cameras.lookups.insert(self.idx, std::mem::take(&mut self.lookups));
        let commands = v.cells_alone(of.0, of.1, size, f);
        self.lookups = v.cameras.lookups.remove(&self.idx).unwrap_or_default();
        std::mem::swap(&mut v.cameras.lookups, &mut self.cameras.lookups);
        self.cameras.spend(v.cameras.drawn);
        Ok(Some(Shot { of, look, size, commands, still: None }))
    }
    /// Some cells of a sheet as on paper, from its corner and at the size they have.
    fn cells_alone(&mut self, i: usize, r: Range, size: (f32, f32), f: &mut Fonts) -> Vec<Command> {
        let Some(h) = self.workbook.sheets.get(i).cloned() else { return vec![] };
        self.idx = i;
        (self.paper, self.cameras.alone) = (true, true);
        self.lookups = self.cameras.lookups.remove(&i).unwrap_or_default();
        let paper = spreadsheet::Print { paper: size, margin: [0.; 6], headings: false, centered: (false, false), ..Default::default() };
        let mut v = self.on_that_paper(&h, &paper, r, (None, None), 1., f).commands;
        self.cameras.lookups.insert(i, std::mem::take(&mut self.lookups));
        render::for_paper(&mut v);
        v
    }
}
/// The cells as a PNG, with the lines around them.
fn as_picture(v: &[Command], (w, h): (f32, f32), detail: f32, painter: &mut render::Painter) -> Option<Vec<u8>> {
    render::clear::png_of(v, [-0.5, -0.5, w + 1., h + 1.], detail, painter)
}
/// What that costs, in cells.
fn cost_of_picture((w, h): (f32, f32), detail: f32) -> usize {
    render::clear::pixels_of(w + 1., h + 1., detail) / PIXELS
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
    spreadsheet::cameras::paint_with(|l| {
        let (mut fonts, mut painter, mut lookups) = (Fonts::default(), render::Painter::default(), HashMap::new());
        Box::new(move |i, r, left| {
            let (w, h) = l.size_seen(i, r)?;
            let size = (w as f32, h as f32);
            *left = left.checked_sub(cost_of_picture(size, DETAIL.0))?;
            let mut v = SheetView::fresh(l.clone());
            v.cameras.inside = vec![(i, r)];
            v.cameras.most = Some(*left);
            std::mem::swap(&mut v.cameras.lookups, &mut lookups);
            let commands = v.cells_alone(i, r, size, &mut fonts);
            std::mem::swap(&mut v.cameras.lookups, &mut lookups);
            *left = left.saturating_sub(v.cameras.drawn);
            as_picture(&commands, size, DETAIL.0, &mut painter)
        })
    });
}

#[cfg(test)]
#[path = "cameras_tests.rs"]
mod tests;
