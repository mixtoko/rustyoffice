//! Does every order of the menus of the texts and the sheets as somebody would, with what its
//! dialog proposes: undoing it leaves the file as it was, doing it again leaves it as it was
//! after the order, and the file that is saved shows the same when it is opened.
use super::*;

/// The parts of a file, without the dates of when it was saved.
pub(super) fn parts(b: &[u8]) -> Vec<(String, Vec<u8>)> {
    let Ok(mut p) = ooxml::Package::from_bytes(b.to_vec()) else { return vec![("text".into(), b.to_vec())] };
    let names: Vec<String> = p.names().map(String::from).collect();
    let mut v: Vec<_> = names.into_iter().filter(|n| !n.starts_with("docProps/")).map(|n| (n.clone(), p.part(&n).unwrap_or_default())).collect();
    v.sort();
    v
}
/// What is not the same in two files, or nothing.
fn unlike(a: &[u8], b: &[u8], all: bool) -> Option<String> {
    if a == b {
        return None;
    }
    let (mut a, mut b) = (parts(a), parts(b));
    if !all {
        // A list or a style that nothing uses any more may stay.
        for v in [&mut a, &mut b] {
            v.retain(|(n, _)| ["word/document.xml", "xl/worksheets/sheet", "xl/tables", "text"].iter().any(|s| n.starts_with(s)));
            for (_, b) in v {
                if let Some(i) = b.windows(8).position(|w| w == b"<w:body>") {
                    b.drain(..i);
                }
                // Up to where there are cells: said on writing any.
                if let Some(i) = b.windows(11).position(|w| w == b"<dimension ") {
                    let n = b[i..].iter().position(|c| *c == b'>').map_or(0, |n| n + 1);
                    b.drain(i..i + n);
                }
            }
        }
    }
    let mut v = vec![];
    for (n, x) in &a {
        match b.iter().find(|y| y.0 == *n) {
            None => v.push(format!("-{n}")),
            Some(y) if y.1 != *x => {
                let i = x.iter().zip(&y.1).position(|(a, b)| a != b).unwrap_or(x.len().min(y.1.len()));
                let cut = |s: &[u8]| String::from_utf8_lossy(&s[i.saturating_sub(60).min(s.len())..(i + 90).min(s.len())]).replace('\n', " ");
                v.push(format!("{n}: «{}» / «{}»", cut(x), cut(&y.1)));
            }
            _ => {}
        }
    }
    v.extend(b.iter().filter(|y| !a.iter().any(|x| x.0 == y.0)).map(|y| format!("+{}", y.0)));
    (!v.is_empty()).then(|| v.join("; "))
}

impl Walk {
    fn press_key(&mut self, k: Key, ctrl: bool) {
        self.app.key(k, Mods { ctrl, ..Default::default() }, None);
        self.settle();
    }
    pub(super) fn file(&mut self) -> Result<Vec<u8>, String> {
        let i = self.app.current;
        self.app.tabs.get_mut(i).ok_or("no tab")?.bytes()
    }
    /// The document from its start, without what is chosen: only what it shows.
    pub(super) fn seen(&mut self) -> (Vec<u32>, Rect) {
        for _ in 0..3 {
            self.app.key(Key::Esc, Mods::default(), None);
        }
        self.press_key(Key::Home, true);
        self.press_key(Key::Down, false);
        self.press_key(Key::Home, true);
        self.app.menu = None;
        let c = self.app.content;
        self.app.move_to(c[0] + c[2] / 2., c[1] + c[3] / 2.);
        self.app.wheel(0., -1e5, Mods::default());
        self.app.move_to(-9., -9.);
        self.settle();
        while self.app.partial() {
            self.paint(1.);
        }
        (self.px.clone(), self.app.content)
    }
    /// Every order of the menus, those of the menus inside others too.
    pub(super) fn orders(&mut self) -> Vec<(String, Action)> {
        let k = self.app.menus_kind();
        let mut v: Vec<(String, Action)> = vec![];
        let mut queue: Vec<(String, Action, usize)> = menus::named_orders(k).into_iter().map(|(n, m, a)| (format!("{m} > {n}"), a, 0)).collect();
        // The menu under the right button, where the cursor is.
        let c = self.app.content;
        self.app.right_click(c[0] + c[2] * 0.4, c[1] + c[3] * 0.3);
        if let Some(bar::Menu { what: bar::List::Options(o), .. }) = self.app.menu.take() {
            queue.extend(o.into_iter().filter(|c| !c.off).filter_map(|c| Some((format!("right > {}", c.text.trim()), c.order?, 0))));
        }
        self.settle();
        while let Some((n, a, d)) = queue.pop() {
            if v.iter().any(|x| x.1 == a) {
                continue;
            }
            if menus::opens_menu(a) && d < 3 {
                queue.extend(self.app.entries_of(a).into_iter().filter(|c| !c.off).filter_map(|c| Some((format!("{n} > {}", c.text.trim()), c.order?, d + 1))));
            }
            v.push((n, a));
        }
        v.reverse();
        v
    }
}

/// Nothing like this pixel is around it in the other image.
pub(super) fn far(a: &[u32], b: &[u32], w: usize, x: usize, y: usize) -> bool {
    let p = a[y * w + x];
    if p == b[y * w + x] {
        return false;
    }
    let near = |q: u32| (0..3).all(|k| ((p >> (8 * k) & 255) as i32 - (q >> (8 * k) & 255) as i32).abs() < 70);
    !(y.saturating_sub(1)..=(y + 1).min(b.len() / w - 1)).any(|y| (x.saturating_sub(1)..=(x + 1).min(w - 1)).any(|x| near(b[y * w + x])))
}
pub(super) fn pixels(a: &(Vec<u32>, Rect), b: &(Vec<u32>, Rect), w: usize) -> Option<String> {
    let c = common(a.1, b.1).map(|v| v as usize);
    let v: Vec<(usize, usize)> = (c[1]..c[1] + c[3]).flat_map(|y| (c[0]..c[0] + c[2]).map(move |x| (x, y))).filter(|&(x, y)| far(&a.0, &b.0, w, x, y) || far(&b.0, &a.0, w, x, y)).collect();
    let f = v.first()?;
    let of = |k: fn(&(usize, usize)) -> usize| (v.iter().map(k).min().unwrap_or(0), v.iter().map(k).max().unwrap_or(0));
    Some(format!("{} pixels, x {:?}, y {:?}, first {f:?}", v.len(), of(|p| p.0), of(|p| p.1)))
}

const SIZE: (usize, usize) = (1180, 900);

/// What goes wrong with an order, one line each.
fn check(name: &str, make: fn(&mut Walk), order: &str, a: Action, how: usize, d: &std::path::Path) -> Vec<String> {
    let mut wrong = vec![];
    let mut w = Walk::new(make, SIZE, false);
    let Ok(b0) = w.file() else { return vec!["cannot be saved before".into()] };
    let tabs = w.app.tabs.len();
    let asked = w.app.open_without_button(a);
    w.settle();
    if how > 0 {
        if !w.app.modal() {
            return vec![];
        }
        w.typed(["", "3", "Texto", "\t2"][how]);
    }
    for _ in 0..3 {
        if w.app.modal() {
            w.press_key(Key::Enter, false);
        }
    }
    if matches!(a, Action::Undo | Action::Redo | Action::Libreoffice | Action::Print | Action::Shared(shared::Cmd::Mail)) {
        return vec![];
    }
    let note = w.app.tabs.get(w.app.current).and_then(|p| p.note.clone());
    let stuck = w.app.modal();
    if w.app.tabs.len() != tabs {
        return vec![];
    }
    let b1 = match w.file() {
        Ok(b) => b,
        Err(e) => return vec![format!("cannot be saved: {e}")],
    };
    if b0 == b1 || unlike(&b0, &b1, true).is_none() {
        if std::env::var_os("ORDERS_IDLE").is_some() {
            wrong.push(format!("idle{} {:?} {}", if stuck { " (dialog open)" } else { "" }, note, asked.map_or(String::new(), |c| format!("{c:?}"))));
        }
        return wrong;
    }
    if std::env::var_os("ORDERS_CHANGE").is_some() {
        wrong.push(format!("changes {}", unlike(&b0, &b1, true).unwrap_or_default()));
    }
    // What is only a setting of the document is not undone.
    let setting = unlike(&b0, &b1, false).is_none();
    let s1 = w.seen();
    // Undone.
    let mut steps = 0;
    #[allow(unused_assignments)] // when nothing is undone
    let mut left = None;
    let mut first = None;
    while steps < 3 && !setting {
        w.press_key(Key::Char('z'), true);
        steps += 1;
        match w.file() {
            Ok(b) => {
                left = unlike(&b0, &b, false);
                first = first.or(left.clone());
            }
            Err(e) => return vec![format!("cannot be saved once undone: {e}")],
        }
        if left.is_none() {
            break;
        }
    }
    if let Some(l) = first {
        if left.is_some() || how == 0 {
            wrong.push(format!("undo ({steps}) leaves {l}"));
        }
    }
    let mut fresh = Walk::new(make, SIZE, false);
    if let Some(x) = pixels(&fresh.seen(), &w.seen(), SIZE.0).filter(|_| !setting) {
        wrong.push(format!("undone, it looks another way: {x}"));
    }
    // Done again.
    for _ in 0..steps {
        w.press_key(Key::Char('y'), true);
    }
    match w.file() {
        Ok(b) => {
            if let Some(l) = unlike(&b1, &b, false) {
                wrong.push(format!("redo gives {l}"));
            }
        }
        Err(e) => wrong.push(format!("cannot be saved once redone: {e}")),
    }
    let s2 = w.seen();
    if let Some(x) = pixels(&s1, &s2, SIZE.0) {
        wrong.push(format!("redone, it looks another way: {x}"));
    }
    // Opened again, in both families of formats.
    let sheet = matches!(w.app.view(), Some(View::Sheet(_)));
    let id = w.app.tabs[w.app.current].id;
    let exts: &[&str] = if name == "csv" { &["xlsx", "ods", "csv"] } else if sheet { &["xlsx", "ods"] } else { &["docx", "odt"] };
    for ext in exts {
        let f = d.join(format!("saved.{ext}"));
        let _ = std::fs::remove_file(&f);
        let mut w = Walk::new(make, SIZE, false);
        w.app.open_without_button(a);
        w.settle();
        if how > 0 {
            w.typed(["", "3", "Texto", "\t2"][how]);
        }
        for _ in 0..3 {
            if w.app.modal() {
                w.press_key(Key::Enter, false);
            }
        }
        let s1 = w.seen();
        let _ = id;
        let lost = match w.app.convert_to(&f) {
            Ok(l) => l,
            Err(e) => {
                wrong.push(format!("{ext} is not saved: {e}"));
                continue;
            }
        };
        let mut o = Walk::new(|_| {}, SIZE, false);
        o.app.open(f.clone());
        o.settle();
        if let Some(x) = pixels(&s1, &o.seen(), SIZE.0) {
            let n = format!("{name}-{}-{how}-{ext}", order.replace(|c: char| !c.is_alphanumeric(), "_"));
            for (w, k) in [(&w, "a"), (&o, "b")] {
                let _ = crate::save_png(&w.px, SIZE.0, SIZE.1, &d.join(format!("{n}-{k}.png")).to_string_lossy());
            }
            wrong.push(format!("{ext} looks another way when opened: {x}{}", if lost.is_empty() { String::new() } else { format!(" (told: {})", lost.join("; ")) }));
        }
        let _ = std::fs::remove_file(f);
    }
    wrong
}

#[test]
#[ignore = "run apart, with an empty home"]
fn orders_undone_redone_and_saved() {
    let Some(d) = std::env::var_os("ORDERS_DIR").map(PathBuf::from) else { return };
    let only = std::env::var("ORDERS_ONLY").unwrap_or_default();
    let named = std::env::var("ORDERS_NAME").unwrap_or_default();
    let starts: Vec<Start> = STARTS.iter().copied().filter(|s| only.is_empty() || only == s.0).collect();
    for (n, make) in starts {
        let v = Walk::new(make, SIZE, false).orders();
        for (name, a) in v {
            if !name.contains(&named) {
                continue;
            }
            for how in 0..4 {
                let dir = d.join(n.replace(' ', "-"));
                let _ = std::fs::create_dir_all(&dir);
                let r = std::panic::catch_unwind(|| check(n, make, &name, a, how, &dir));
                match r {
                    Ok(v) => v.into_iter().for_each(|l| eprintln!("@@ [{n}] {name} ({a:?}) #{how}: {l}")),
                    Err(_) => eprintln!("@@ [{n}] {name} ({a:?}) #{how}: PANIC"),
                }
            }
        }
    }
}

pub(super) const STARTS: [Start; 10] = [
    ("writer", writer),
    ("writer selected", writer_selected),
    ("writer table", in_table),
    ("writer list", writer_list),
    ("calc", in_data),
    ("calc range", calc_range),
    ("calc chart", calc_chart),
    ("calc column", calc_column),
    ("csv", csv),
    ("writer picture", writer_picture),
];
fn arrows(w: &mut Walk, k: Key, n: usize, shift: bool) {
    for _ in 0..n {
        w.app.key(k, Mods { shift, ..Default::default() }, None);
    }
    w.settle();
}
fn writer_selected(w: &mut Walk) {
    writer(w);
    w.typed("Otra frase, la segunda.\nY la tercera");
    arrows(w, Key::Up, 1, false);
    arrows(w, Key::Home, 1, false);
    arrows(w, Key::Right, 10, true);
}
fn in_table(w: &mut Walk) {
    writer(w);
    w.app.make(Action::Table(3, 3));
    w.settle();
    w.typed("Mes\tVentas\tZona\tEnero\t10\tSur\tFebrero\t20");
}
fn writer_list(w: &mut Walk) {
    writer(w);
    w.app.make(Action::ListText(true));
    w.typed("uno\ndos\ntres");
    arrows(w, Key::Up, 1, false);
}
fn sales(w: &mut Walk) {
    w.app.suite.component = crate::component::Component::Calc;
    w.app.new_workbook();
    w.settle();
    w.typed("Mes\tVentas\tZona\tFecha\nEnero\t10\tSur\t1/2/2026\nFebrero\t20,5\tNorte\t3/4/2026\nMarzo\t15\tSur\t5/6/2026\nTotal\t=SUMA(B2:B4)\n");
}
fn in_data(w: &mut Walk) {
    sales(w);
    w.press_key(Key::Home, true);
    arrows(w, Key::Down, 1, false);
    arrows(w, Key::Right, 1, false);
}
fn calc_range(w: &mut Walk) {
    sales(w);
    w.press_key(Key::Home, true);
    arrows(w, Key::Right, 3, true);
    arrows(w, Key::Down, 3, true);
}
/// A text of its own, opened from where it is.
fn csv(w: &mut Walk) {
    let f = std::env::temp_dir().join(format!("orders-{}.csv", std::process::id()));
    std::fs::write(&f, "Mes;Ventas;Zona\nEnero;10;Sur\nFebrero;20,5;Norte\n;;\n\"a;b\";007;\n").unwrap();
    w.app.suite.component = crate::component::Component::Calc;
    w.app.open(f);
    w.settle();
    for _ in 0..2 {
        if w.app.modal() {
            w.press_key(Key::Enter, false);
        }
    }
    arrows(w, Key::Down, 1, false);
    arrows(w, Key::Right, 1, false);
    // Until something is changed there is no editor.
    w.typed("11\n");
    arrows(w, Key::Up, 1, false);
}
fn writer_picture(w: &mut Walk) {
    writer(w);
    let (px, id) = (vec![0xFF_3366u32; 60 * 40], w.app.tabs[w.app.current].id);
    let f = std::env::temp_dir().join(format!("orders-{}.png", std::process::id()));
    crate::save_png(&px, 60, 40, &f.to_string_lossy()).unwrap();
    w.app.set_image(id, f);
    w.settle();
    arrows(w, Key::Left, 1, true);
}
fn calc_column(w: &mut Walk) {
    in_data(w);
    w.press_key(Key::Char(' '), true);
}
