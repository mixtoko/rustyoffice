//! The layouts in small, in the menus where one is chosen: the background of each one, and its placeholders on it.
use super::*;
use crate::ui::ribbon::icons::{self, Icon, Paint};
use render::canvas::{rgb8, Canvas};
use std::time::{Duration, Instant};

/// The height of an entry with its picture, and what this takes before the name.
pub(in crate::ui) const ROW: f32 = 46.;
pub(in crate::ui) const ROOM: f32 = 74.;
const TALL: f32 = 38.;
/// In pixels, to draw them once for any scale of the screen.
const PX: f32 = 128.;
/// A file with many heavy layouts opens its menu all the same, with the placeholders alone in the last ones.
/// The tests do not depend on how loaded the computer is.
const LONGEST: Duration = Duration::from_millis(if cfg!(test) { 20_000 } else { 60 });

/// One layout: its background with what it always shows, and where its placeholders are, from 0 to 1.
pub(super) struct Sample {
    picture: Option<Arc<Vec<u8>>>,
    /// Width over height.
    shape: f32,
    boxes: Vec<([f32; 4], &'static str)>,
}
/// The layout that an entry of a menu is of.
pub(in crate::ui) fn of(a: Option<Action>) -> Option<u8> {
    match a {
        Some(Action::Impress(Op::New(k) | Op::Layout(k))) => Some(k),
        _ => None,
    }
}
fn kind(f: &ShapeView) -> &'static str {
    match f.placeholder.as_deref() {
        Some("title" | "ctrTitle") => "title",
        Some("subTitle") => "sub",
        Some("pic" | "clipArt") => "pic",
        Some("dt" | "ftr" | "sldNum" | "hdr") => "",
        _ => "body",
    }
}

impl App {
    /// Draws them again: what they are of may have changed since the last menu.
    pub(super) fn draw_layouts(&mut self) {
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        let Some(e) = v.editor.as_mut() else { return };
        let (start, mut painter) = (Instant::now(), Painter::default());
        let mut all = vec![];
        for k in 0..e.layouts().len().min(40) {
            let Ok((page, shapes)) = e.layout_page(k, &mut self.fonts) else { break };
            let (pw, ph) = (page.width.max(1.), page.height.max(1.));
            let boxes = shapes.iter().filter(|f| f.placeholder.is_some()).map(|f| ([f.bbox[0] / pw, f.bbox[1] / ph, f.bbox[2] / pw, f.bbox[3] / ph], kind(f))).filter(|b| !b.1.is_empty()).collect();
            let prompts: usize = shapes.iter().map(|f| f.track.len()).sum();
            let (w, h) = (PX as usize, (PX * (ph / pw).clamp(0.2, 2.)).round() as usize);
            let mut px = vec![0xFFFFFF; w * h];
            let cmds = &page.commands[..page.commands.len().saturating_sub(prompts)];
            loop {
                painter.unfinished = false;
                painter.paint(&mut Canvas::new(&mut px, w, h), cmds, PX / pw, 0., 0.);
                // A picture is read in another thread.
                if !painter.unfinished || start.elapsed() > LONGEST {
                    break;
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            let picture = render::image_write::png_with(&rgb8(&px), w as u32, h as u32, image::ExtendedColorType::Rgb8, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Sub);
            all.push(Sample { picture: picture.map(Arc::new), shape: w as f32 / h as f32, boxes });
            if start.elapsed() > LONGEST * 3 {
                break;
            }
        }
        v.extra.layouts = all;
    }
    /// The picture of layout `k` at the beginning of an entry of that height.
    pub(in crate::ui) fn paint_layout_entry(&mut self, o: &mut Vec<Command>, k: u8, (x, y): (f32, f32), t: &Theme) {
        let Some(s) = self.slides().and_then(|v| v.extra.layouts.get(k as usize)) else { return };
        let w = (TALL * s.shape).min(ROOM - 6.);
        let h = w / s.shape;
        let c = [x + (ROOM - 6. - w) / 2., y + (ROW - h) / 2., w, h];
        o.push(Command::Rect { x: c[0], y: c[1], w, h, color: 0xFFFFFF });
        if let Some(p) = &s.picture {
            o.push(Command::Image { x: c[0], y: c[1], w, h, data: p.clone(), clip: [0.; 4] });
        }
        // Seen over a light background and over a dark one.
        const INK: u32 = 0x808890;
        let boxes = s.boxes.clone();
        let mut draw: Vec<(Icon, (f32, f32), f32)> = vec![];
        for (b, kind) in boxes {
            let [bx, by, bw, bh] = [c[0] + b[0] * w, c[1] + b[1] * h, b[2] * w, b[3] * h];
            let mut bar = |x: f32, y: f32, w: f32, h: f32| o.push(Command::Rect { x, y, w, h, color: INK });
            match kind {
                "title" => bar(bx + bw * 0.15, by + bh / 2. - 1.25, bw * 0.7, 2.5),
                "sub" => bar(bx + bw * 0.25, by + bh / 2. - 0.6, bw * 0.5, 1.2),
                "pic" => {
                    o.extend(render::frame(bx, by, bw, bh, 0.75, INK));
                    draw.push((icons::PICTURE, (bx + bw / 2., by + bh / 2.), bw.min(bh).min(14.)));
                }
                _ => {
                    o.extend(render::frame(bx, by, bw, bh, 0.75, INK));
                    let lines = ((bh - 2.) / 4.).floor().clamp(0., 3.) as usize;
                    for i in 0..lines {
                        o.push(Command::Rect { x: bx + 2.5, y: by + 3. + i as f32 * 4., w: (bw - 5.).max(1.) * [0.9, 0.7, 0.8][i], h: 1., color: INK });
                    }
                }
            }
        }
        for (i, at, size) in draw {
            self.draw_icon(o, i, at, size, &Paint { main: INK, accent: INK, pale: INK, paper: 0xFFFFFF, given: None });
        }
        o.extend(render::frame(c[0], c[1], w, h, 1. / self.e, t.line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn the_menu_shows_each_layout() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        for a in [Op::NewSlideMenu, Op::LayoutMenu] {
            b.app.make(Action::Impress(a));
            let v = b.app.slides().unwrap();
            let n = v.editor.as_ref().unwrap().layouts().len();
            let all = &v.extra.layouts;
            assert!(all.iter().filter(|s| s.boxes.iter().any(|b| b.1 == "title")).count() > 5);
            assert!(!all.is_empty() && all.len() <= n);
            b.paint();
            let rows: Vec<Rect> = b.app.areas.iter().filter(|z| of(Some(z.1)).is_some()).map(|z| z.0).collect();
            assert!(rows.len() == n && rows.iter().all(|r| r[3] == ROW), "{rows:?}");
            b.app.menu = None;
        }
    }
}
