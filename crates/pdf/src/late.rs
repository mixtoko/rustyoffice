//! The drawing of the pages of a long document is compressed by other threads. What is written after
//! one of them waits behind it, so the file is the same as with a single thread.
use crate::compressed;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Fewer pages than these are not worth a thread.
const MANY_PAGES: usize = 12;
const THREADS: usize = 3;

/// What is to be compressed and what is ready, with the object that each one is.
#[derive(Default)]
struct Work {
    plain: VecDeque<(usize, Vec<u8>)>,
    ready: Vec<(usize, Vec<u8>)>,
    over: bool,
}
#[derive(Default)]
struct Shared {
    work: Mutex<Work>,
    /// Something of it has changed.
    news: Condvar,
}
impl Shared {
    fn work(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn wait<'a>(&self, g: MutexGuard<'a, Work>) -> MutexGuard<'a, Work> {
        self.news.wait(g).unwrap_or_else(PoisonError::into_inner)
    }
    fn compress(&self) {
        let mut g = self.work();
        while !g.over {
            let Some((id, plain)) = g.plain.pop_front() else {
                g = self.wait(g);
                continue;
            };
            drop(g);
            let b = std::panic::catch_unwind(|| compressed(&plain));
            g = self.work();
            match b {
                Ok(b) => g.ready.push((id, b)),
                // Left for the one that waits for it.
                Err(_) => {
                    g.plain.push_front((id, plain));
                    g.over = true;
                }
            }
            self.news.notify_all();
        }
    }
}
/// Something being compressed.
pub struct Wait {
    pub id: usize,
    /// What goes behind it, and which objects start there.
    pub after: Vec<u8>,
    pub starts: Vec<(usize, usize)>,
}

#[derive(Default)]
pub struct Late {
    pub waiting: VecDeque<Wait>,
    shared: Arc<Shared>,
    threads: usize,
}
impl Late {
    /// With as many threads as are worth it for so many pages. They end when this is dropped.
    pub fn with_pages(pages: usize) -> Late {
        let free = std::thread::available_parallelism().map_or(1, |n| n.get()) - 1;
        #[cfg(test)]
        let free = if ALONE.get() { 0 } else { free.max(1) };
        let mut late = Late::default();
        if pages < MANY_PAGES || free == 0 {
            return late;
        }
        for _ in 0..free.min(THREADS) {
            let shared = late.shared.clone();
            let work = move || shared.compress();
            late.threads += std::thread::Builder::new().name("deflate".into()).spawn(work).is_ok() as usize;
        }
        late
    }
    pub fn takes(&self) -> bool {
        self.threads > 0
    }
    /// Too many are waiting: what they hold would add up.
    pub fn is_full(&self) -> bool {
        self.waiting.len() > 4 * self.threads
    }
    pub fn add(&mut self, id: usize, plain: Vec<u8>) {
        self.shared.work().plain.push_back((id, plain));
        self.shared.news.notify_all();
        self.waiting.push_back(Wait { id, after: vec![], starts: vec![] });
    }
    /// The first of those that wait, compressed: here, if no thread has begun with it.
    pub fn next(&mut self) -> Option<(Wait, Vec<u8>)> {
        let w = self.waiting.pop_front()?;
        let mut g = self.shared.work();
        loop {
            if let Some(i) = g.ready.iter().position(|x| x.0 == w.id) {
                return Some((w, g.ready.swap_remove(i).1));
            }
            if let Some(i) = g.plain.iter().position(|x| x.0 == w.id) {
                let (_, plain) = g.plain.remove(i)?;
                drop(g);
                return Some((w, compressed(&plain)));
            }
            g = self.shared.wait(g);
        }
    }
}
impl Drop for Late {
    fn drop(&mut self) {
        self.shared.work().over = true;
        self.shared.news.notify_all();
    }
}

// To compare with a file written by a single thread.
#[cfg(test)]
thread_local!(static ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

#[cfg(test)]
mod tests {
    use super::ALONE;
    use crate::{create_with, options::Options};
    use layout::{Page, PageLink};
    use render::{Command, Fonts};
    use std::sync::atomic::AtomicBool;

    /// The same bytes with threads and without them, with other objects between the pages.
    #[test]
    fn threads_change_nothing() {
        let mut f = Fonts::default();
        let face = f.find("Carlito", false, false);
        let pages: Vec<Page> = (0..60u32)
            .map(|i| {
                let text = |k: u32| Command::Text { x: 20., y: 10. + 12. * k as f32, size: 10., color: k * 7, shape: f.shape_text(&face, &format!("line {k} of page {i}")), rotation: 0. };
                let mut commands: Vec<Command> = (0..i * 37 % 60).map(text).collect();
                let picture = render::image_write::png_of(&image::RgbaImage::from_pixel(3 + i, 4, image::Rgba([i as u8, 30, 30, 255])).into()).unwrap();
                commands.push(Command::Image { x: 5., y: 5., w: 30., h: 30., data: picture.into(), clip: [0.; 4] });
                let links = vec![PageLink { turn: 0., bbox: [1., 2., 3., 4.], target: "https://example.org/".into() }];
                Page { width: 300., height: 800., commands, links, ..Default::default() }
            })
            .collect();
        let write = |alone: bool| {
            ALONE.set(alone);
            create_with(&pages, &Options::with_title("t"), &AtomicBool::new(false)).unwrap()
        };
        let (a, b) = (write(true), write(false));
        assert!(a.len() > 10_000 && a == b);
        assert!(create_with(&pages, &Options::default(), &AtomicBool::new(true)).is_none());
    }
}
