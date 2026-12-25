//! What each order of the menus costs in a file. Two files, one with ten times as much as the
//! other, tell which orders grow more than what they go over:
//! `COST_FILE=big.docx COST_STATE=all cargo test -p app costs_of_orders -- --ignored --nocapture`.
use super::*;

/// Processor time of the whole program, other threads too.
fn spent() -> f64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let v: Vec<f64> = s.rsplit(") ").next().unwrap_or("").split(' ').skip(11).take(2).filter_map(|x| x.parse().ok()).collect();
    v.iter().sum::<f64>() * 10.
}
fn open(w: &mut Walk) {
    w.app.open(std::env::var_os("COST_FILE").unwrap().into());
    w.settle();
    let ctrl = Mods { ctrl: true, ..Default::default() };
    let shift = Mods { shift: true, ..Default::default() };
    match std::env::var("COST_STATE").as_deref() {
        Ok("all") => drop(w.app.key(Key::Char('a'), ctrl, None)),
        Ok("end") => drop(w.app.key(Key::End, ctrl, None)),
        Ok("column") => drop(w.app.key(Key::Char(' '), ctrl, None)),
        Ok("some") => (0..5).for_each(|_| drop(w.app.key(Key::Down, shift, None))),
        // Next object.
        Ok("shape") => (0..3).for_each(|_| drop(w.app.key(Key::Tab, Mods::default(), None))),
        _ => (0..3).for_each(|_| drop(w.app.key(Key::Down, Mods::default(), None))),
    }
    w.settle();
}

#[test]
#[ignore = "run apart, with a big file"]
fn costs_of_orders() {
    if std::env::var_os("COST_FILE").is_none() {
        return;
    }
    let (part, of) = std::env::var("COST_PART").ok().and_then(|s| s.split_once('/').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((0usize, 1usize));
    let named = std::env::var("COST_NAME").unwrap_or_default();
    let v = Walk::new(open, (1180, 800), false).orders();
    for (i, (name, a)) in v.into_iter().enumerate() {
        let s = format!("{a:?}");
        if i % of != part || !name.contains(&named) || ["Print", "Mail", "Libreoffice", "Help", "Web", "Donat", "Quit", "Export"].iter().any(|x| s.contains(x)) {
            continue;
        }
        let r = std::panic::catch_unwind(|| {
            let mut w = Walk::new(open, (1180, 800), false);
            let mut out = vec![];
            let mut time = |w: &mut Walk, f: &mut dyn FnMut(&mut Walk)| {
                let (t, p) = (testdir::CpuTimer::start(), spent());
                f(w);
                w.settle();
                while w.app.partial() {
                    w.paint(1.);
                }
                out.push(format!("{:.1}/{:.0}", t.elapsed().as_secs_f64() * 1e3, spent() - p));
            };
            time(&mut w, &mut |w| drop(w.app.open_without_button(a)));
            time(&mut w, &mut |w| {
                for _ in 0..3 {
                    if w.app.modal() {
                        w.app.key(Key::Enter, Mods::default(), None);
                        w.settle();
                    }
                }
            });
            time(&mut w, &mut |w| {
                if w.app.modal() {
                    w.app.key(Key::Esc, Mods::default(), None);
                }
                w.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
            });
            out.join("\t")
        });
        eprintln!("@@\t{name}\t{}", r.unwrap_or("PANIC".into()));
    }
}
