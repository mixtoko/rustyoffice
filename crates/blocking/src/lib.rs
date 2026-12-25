//! What zbus uses of the `blocking` crate, and only that. The original keeps its threads for ever
//! (1.7.0: they only end above the limit) and each looks twice a second whether there is work, so
//! a program with accessibility on is never still. The bus calls this a handful of times while it
//! connects: a thread for each, that ends with it, costs less than keeping them.
use async_task::{Builder, Runnable, Task};
use std::sync::{Arc, Mutex, PoisonError};

/// Runs `f` on a thread of its own. As with the original, dropping the task cancels it if it has not started.
pub fn unblock<T: Send + 'static, F: FnOnce() -> T + Send + 'static>(f: F) -> Task<T> {
    let (runnable, task) = Builder::new().propagate_panic(true).spawn(move |()| async move { f() }, start);
    runnable.schedule();
    task
}
fn start(r: Runnable) {
    let r = Arc::new(Mutex::new(Some(r)));
    let its = r.clone();
    let run = move |r: &Mutex<Option<Runnable>>| {
        let r = r.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(r) = r {
            r.run();
        }
    };
    // Without threads left it is done here: late, but done.
    if std::thread::Builder::new().name("blocking".into()).spawn(move || run(&its)).is_err() {
        run(&r);
    }
}

#[cfg(test)]
mod tests {
    use super::unblock;
    use std::future::Future;
    use std::sync::{mpsc, Arc};
    use std::task::{Context, Poll, Wake, Waker};

    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    fn wait<F: Future>(f: F) -> F::Output {
        let mut f = Box::pin(f);
        let w = Waker::from(Arc::new(Unpark(std::thread::current())));
        loop {
            match f.as_mut().poll(&mut Context::from_waker(&w)) {
                Poll::Ready(x) => return x,
                Poll::Pending => std::thread::park(),
            }
        }
    }

    #[test]
    fn it_comes_back_from_another_thread() {
        let here = std::thread::current().id();
        assert_ne!(wait(unblock(|| std::thread::current().id())), here);
        // Many at once, each with its own.
        let v: Vec<_> = (0..40).map(|i| unblock(move || i * 2)).collect();
        assert_eq!(v.into_iter().map(wait).sum::<i32>(), 1560);
    }
    #[test]
    fn a_detached_one_ends_and_so_does_its_thread() {
        struct Gone(mpsc::Sender<()>);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = self.0.send(());
            }
        }
        thread_local!(static MARK: std::cell::RefCell<Option<Gone>> = const { std::cell::RefCell::new(None) });
        let (s, r) = mpsc::channel();
        unblock(move || MARK.with(|m| *m.borrow_mut() = Some(Gone(s)))).detach();
        // What a thread keeps is dropped when it ends.
        r.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
    }
    #[test]
    fn a_panic_reaches_who_waits() {
        let t = unblock(|| panic!("on purpose"));
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| wait(t))).is_err());
    }
}
