//! The drawing of the pages of a long document is compressed by other threads. What is written after
//! one of them waits behind it, so the file is the same as with a single thread.
use crate::compressed;
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

/// Fewer pages than these are not worth a thread.
const MANY_PAGES: usize = 12;
const THREADS: usize = 3;

type Job = (Arc<Vec<u8>>, Sender<Vec<u8>>);

/// Something being compressed.
pub struct Wait {
    pub id: usize,
    plain: Arc<Vec<u8>>,
    done: Receiver<Vec<u8>>,
    /// What goes behind it, and which objects start there.
    pub after: Vec<u8>,
    pub starts: Vec<(usize, usize)>,
}
impl Wait {
    pub fn finished(&mut self) -> Vec<u8> {
        // Without an answer the thread is gone: done here.
        self.done.recv().unwrap_or_else(|_| compressed(&self.plain))
    }
}

#[derive(Default)]
pub struct Late {
    pub waiting: VecDeque<Wait>,
    jobs: Option<Sender<Job>>,
    threads: usize,
}
impl Late {
    /// With as many threads as are worth it for so many pages. They end when this is dropped.
    pub fn with_pages(pages: usize) -> Late {
        let free = std::thread::available_parallelism().map_or(1, |n| n.get()) - 1;
        #[cfg(test)]
        let free = if ALONE.get() { 0 } else { free.max(1) };
        if pages < MANY_PAGES || free == 0 {
            return Late::default();
        }
        let (jobs, take) = channel::<Job>();
        let take = Arc::new(Mutex::new(take));
        let work = |_: &usize| {
            let take = take.clone();
            let work = move || loop {
                let job = take.lock().unwrap_or_else(PoisonError::into_inner).recv();
                let Ok((plain, done)) = job else { return };
                // Nobody waits for it if the export was cancelled.
                let _ = done.send(compressed(&plain));
            };
            std::thread::Builder::new().name("deflate".into()).spawn(work).is_ok()
        };
        let threads = (0..free.min(THREADS)).filter(work).count();
        Late { waiting: VecDeque::new(), jobs: (threads > 0).then_some(jobs), threads }
    }
    pub fn takes(&self) -> bool {
        self.jobs.is_some()
    }
    /// Too many are waiting: what they hold would add up.
    pub fn is_full(&self) -> bool {
        self.waiting.len() > 4 * self.threads
    }
    pub fn add(&mut self, id: usize, plain: Vec<u8>) {
        let (plain, (tx, done)) = (Arc::new(plain), channel());
        if let Some(j) = &self.jobs {
            let _ = j.send((plain.clone(), tx));
        }
        self.waiting.push_back(Wait { id, plain, done, after: vec![], starts: vec![] });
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
                let links = vec![PageLink { bbox: [1., 2., 3., 4.], target: "https://example.org/".into() }];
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
