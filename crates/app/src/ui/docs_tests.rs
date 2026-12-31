//! What the pages in `docs/` and the READMEs name is in the program: menus, orders, tabs of the
//! ribbon and keys, with the names they have there, in English and in Spanish.
use super::menus::{table::ribbon as places, Kind};
use super::ribbon::{Entry, Item, Mini};
use super::tests::Bench;
use super::*;
use crate::lang::{set_global, Lang};

const KINDS: [(Kind, &str, fn(&mut App)); 4] = [(Kind::Writer, "RustyWriter", App::new_document), (Kind::Calc, "RustyCalc", App::new_workbook), (Kind::Impress, "RustyImpress", App::new_presentation), (Kind::Draw, "RustyDraw", App::new_drawing)];

/// Something of the menus, as the ribbon and the keyboard have it.
struct Place {
    path: Vec<String>,
    /// The tabs and groups of the ribbon with it: Home > Font.
    ribbon: Vec<String>,
    /// Its keys: the usual ones, and with those of Microsoft Office.
    keys: [Vec<String>; 2],
}
fn bare(s: &str) -> &str {
    s.trim().trim_end_matches(['…', ' ', '▸'])
}
/// A tab and a group of the ribbon, the orders and submenus in it, and what its buttons say.
struct Tab {
    name: String,
    orders: Vec<Result<Action, &'static str>>,
    buttons: Vec<&'static str>,
}
fn ribbon(k: Kind) -> Vec<Tab> {
    let list = |v: &'static [Entry], o: &mut Vec<_>| {
        o.extend(v.iter().filter_map(|e| match *e {
            Entry::Order(a) => Some(Ok(a)),
            Entry::Inside(p) | Entry::Under(p) => Some(Err(p)),
            _ => None,
        }))
    };
    let mut all = vec![];
    for t in places::tabs(k) {
        for g in t.groups {
            let mut o: Vec<_> = g.corner.into_iter().map(Ok).collect();
            let mut buttons = vec![];
            for i in g.items {
                if let Item::Big(_, s, _) | Item::Small(_, s, _) | Item::BigList(_, s, _) | Item::SmallList(_, s, _) | Item::Both(_, s, ..) | Item::SmallBoth(_, s, ..) = *i {
                    buttons.push(bare(menus::named(s)));
                }
                match *i {
                    Item::Big(_, _, a) | Item::Small(_, _, a) => o.push(Ok(a)),
                    Item::BigList(_, _, v) | Item::SmallList(_, _, v) => list(v, &mut o),
                    Item::Both(_, _, a, v) | Item::SmallBoth(_, _, a, v) => {
                        o.push(Ok(a));
                        list(v, &mut o);
                    }
                    Item::Two(a, b) => {
                        for m in a.iter().chain(b) {
                            match *m {
                                Mini::Icon(_, a) | Mini::Letter(a) | Mini::Combo(_, a) | Mini::Spare(_, a) | Mini::Named(_, _, a) | Mini::Value(_, _, a) => o.push(Ok(a)),
                                Mini::List(_, _, v) => list(v, &mut o),
                                Mini::Both(_, a, v) => {
                                    o.push(Ok(a));
                                    list(v, &mut o);
                                }
                                Mini::Gap | Mini::Measure(..) => {}
                            }
                        }
                    }
                    Item::Gallery(a, _) | Item::Tables(a) => o.push(Ok(a)),
                    Item::Styles | Item::Quick(_) => {}
                }
            }
            all.push(Tab { name: format!("{} > {}", menus::named(t.name), menus::named(g.name)), orders: o, buttons });
        }
    }
    all
}
fn program(k: usize) -> Vec<Place> {
    let (kind, _, new) = KINDS[k];
    let mut b = Bench::new();
    new(&mut b.app);
    b.wait();
    b.paint();
    let tabs = ribbon(kind);
    let keys = |a: Action, set| {
        b.app.key_set.set(Some(set));
        b.app.all_keys_of(a)
    };
    menus::places_shown(kind)
        .into_iter()
        .map(|(path, what)| {
            let above = |p: &str| what.as_ref().err().is_some_and(|w| w == p || w.starts_with(&format!("{p}/")));
            let ribbon = tabs.iter().filter(|t| path.last().is_some_and(|n| t.buttons.contains(&bare(n))) || t.orders.iter().any(|x| match (x, &what) {
                (Ok(a), Ok(b)) => menus::whole(*a) == menus::whole(*b),
                (Err(p), Ok(b)) => menus::rows_in(kind, p).iter().flatten().any(|r| matches!(r.row, menus::Row::Do(_, a) | menus::Row::Own(_, a) | menus::Row::Always(_, _, a) if menus::whole(a) == menus::whole(*b))),
                (Err(p), Err(_)) => above(p),
                _ => false,
            }));
            let ribbon = ribbon.map(|t| t.name.clone()).collect();
            let keys = match what {
                Ok(a) => [keys(a, keys::Set::Usual), keys(a, keys::Set::Microsoft)],
                Err(_) => Default::default(),
            };
            Place { path: path.iter().map(|s| bare(s).to_string()).collect(), ribbon, keys }
        })
        .collect()
}

const PAGES: [(Lang, &str); 8] = [
    (Lang::En, "docs/guide.md"),
    (Lang::En, "docs/coming-from-office.md"),
    (Lang::En, "docs/features.md"),
    (Lang::En, "README.md"),
    (Lang::Es, "docs/guide.es.md"),
    (Lang::Es, "docs/coming-from-office.es.md"),
    (Lang::Es, "docs/features.es.md"),
    (Lang::Es, "README.es.md"),
];
fn page(file: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file)).unwrap().replace("\r\n", "\n")
}
/// What is not of the program: the settings of the systems.
const OTHERS: [&str; 6] = ["Settings", "Configuración", "Ajustes", "Ajustes del Sistema", "right-click", "clic derecho"];
/// Keys that no table has: those of the texts, of the cells, of the show and of the ribbon, that
/// each part of the program sees to and has its own tests for.
const BY_PART: &[&str] = &[
    "Ctrl+F1", "Shift+F10", "Mayús+F10", "Shift+Tab", "Mayús+Tab", "Ctrl+Shift+F9", "Ctrl+Mayús+F9",
    // The options of the search.
    "Alt+C", "Alt+W", "Alt+R", "Alt+P", "Alt+F", "Alt+S", "Alt+L", "Alt+M",
    // Several keys, and the mouse.
    "Ctrl+Shift+1…6", "Ctrl+Mayús+1…6", "Alt+letter", "Alt+letra", "Ctrl+Page", "Ctrl+Shift+Page", "Ctrl+", "Ctrl+Shift+", "Ctrl+Mayús+", "Ctrl+plus", "Ctrl+más",
    "Ctrl+click", "Ctrl+clic", "Alt+click", "Alt+clic", "Shift+click", "Mayús+clic", "Ctrl+drag", "Ctrl+wheel", "Ctrl+rueda",
];
/// Orders that are in a menu only when they can be done: a saved file, or one with a password.
const SOMETIMES: [&str; 6] = ["Digital Signatures", "Sign Digitally", "Remove Password", "Firmas digitales", "Firmar digitalmente", "Quitar la contraseña"];

/// The texts of the interface, as the options and the tabs of the dialogs have them.
fn interface(l: Lang) -> Vec<String> {
    let t = page("crates/app/i18n/en.tsv");
    let mut v: Vec<String> = t.lines().filter_map(|x| x.split_once('\t')).map(|(es, en)| bare(if l == Lang::En { en } else { es.rsplit("::").next().unwrap_or(es) }).trim_start_matches("✓ ").trim().to_string()).filter(|s| s.chars().count() > 2).collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.len()));
    v
}
/// The longest of the names that `s` begins with.
fn longest<'a>(s: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let ends = |n: &str| !s[n.len()..].starts_with(char::is_alphanumeric);
    names.filter(|n| !n.is_empty() && s.starts_with(n) && ends(n)).max_by_key(|n| n.len())
}
/// Every `Menu > Order` and `Tab > Group` of the pages, and what follows inside a dialog.
#[test]
fn orders_named_exist() {
    let mut wrong = vec![];
    for l in [Lang::En, Lang::Es] {
        set_global(l);
        let mut all: Vec<Vec<String>> = (0..KINDS.len()).flat_map(program).map(|p| p.path).collect();
        for (k, ..) in KINDS {
            all.extend(ribbon(k).into_iter().map(|t| t.name.split(" > ").map(String::from).collect()));
        }
        let texts = interface(l);
        for (_, file) in PAGES.iter().filter(|p| p.0 == l) {
            for line in page(file).lines() {
                let mut from = 0;
                while let Some(i) = line[from..].find(" > ").map(|i| i + from) {
                    let before = &line[..i];
                    from = i + 3;
                    if OTHERS.iter().any(|o| before.ends_with(o)) {
                        break;
                    }
                    let Some(top) = all.iter().map(|p| p[0].as_str()).filter(|t| before.ends_with(t)).max_by_key(|t| t.len()) else {
                        wrong.push(format!("{file}: no menu before « > » in «{}»", tail(before)));
                        continue;
                    };
                    let mut at = vec![top.to_string()];
                    loop {
                        let rest = &line[from..];
                        let inside = all.iter().filter(|p| p.len() == at.len() + 1 && p.starts_with(&at)).map(|p| p[at.len()].as_str());
                        // After an order, what its dialog has.
                        let none = inside.clone().next().is_none();
                        let Some(n) = longest(rest, inside.chain(SOMETIMES)).or_else(|| longest(rest, texts.iter().filter(|_| none).map(|s| s.as_str()))) else {
                            wrong.push(format!("{file}: {} > {}", at.join(" > "), rest.chars().take(40).collect::<String>()));
                            break;
                        };
                        at.push(n.to_string());
                        from += n.len();
                        let rest = line[from..].trim_start_matches('…');
                        from = line.len() - rest.len();
                        if !rest.starts_with(" > ") {
                            break;
                        }
                        from += 3;
                    }
                }
            }
        }
    }
    set_global(Lang::Es);
    assert!(wrong.is_empty(), "{} are not in the program:\n{}", wrong.len(), wrong.join("\n"));
}
fn tail(s: &str) -> String {
    s.chars().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect()
}
/// Every combination of keys and every function key of the pages does something.
#[test]
fn keys_named_exist() {
    let mut wrong = std::collections::BTreeSet::new();
    for l in [Lang::En, Lang::Es] {
        set_global(l);
        // Whatever the order in which they are written.
        let sorted = |k: &str| {
            let cut = k.char_indices().next_back().and_then(|(i, _)| k[..i].rfind('+')).map_or(0, |i| i + 1);
            let mut m: Vec<&str> = k[..cut].split_terminator('+').collect();
            m.sort_unstable();
            (m.join("+"), k[cut..].to_string())
        };
        let known: Vec<_> = keys::all_shown().iter().map(|k| sorted(k)).collect();
        for (_, file) in PAGES.iter().filter(|p| p.0 == l) {
            for w in page(file).split([' ', '\n', '(', ')', '`', '|', '*', '/', '"', '«', '»', '“', '”']) {
                // A comma, a point or a colon can be the key itself.
                let w = if w.ends_with(['+', '-']) { w } else { w.trim_end_matches([',', '.', ':', ';']) };
                let key = ["Ctrl+", "Alt+", "Shift+", "Mayús+"].iter().any(|m| w.starts_with(m)) || w.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)));
                if key && !known.contains(&sorted(w)) && !BY_PART.contains(&w) {
                    wrong.insert(format!("{file}: {w}"));
                }
            }
        }
    }
    set_global(Lang::Es);
    assert!(wrong.is_empty(), "no table of keys has:\n{}", wrong.into_iter().collect::<Vec<_>>().join("\n"));
}
/// The tables of «coming from office»: what is looked for, the order in the menus, its place in
/// the ribbon, its keys and those with the shortcuts of Microsoft Office.
#[test]
fn tables_are_right() {
    let mut wrong = vec![];
    for (l, file) in PAGES.into_iter().filter(|p| p.1.contains("coming")) {
        set_global(l);
        let programs: Vec<Vec<Place>> = (0..KINDS.len()).map(program).collect();
        let mut here: Vec<usize> = vec![];
        let mut rows = 0;
        for line in page(file).lines() {
            if let Some(t) = line.strip_prefix("## ") {
                // What is not under a program is for the four.
                here = KINDS.iter().position(|k| k.1 == t).map_or((0..KINDS.len()).collect(), |k| vec![k]);
            }
            let cells: Vec<&str> = line.split(" | ").map(|c| c.trim_matches([' ', '|'])).collect();
            let Some(path) = cells.get(1).and_then(|c| c.strip_prefix("**")?.strip_suffix("**")).filter(|c| c.contains(" > ")) else { continue };
            rows += 1;
            for k in &here {
                let Some(p) = programs[*k].iter().find(|p| p.path.iter().map(String::as_str).eq(path.split(" > ").map(bare))) else {
                    wrong.push(format!("{file}, {}: {path} is not there", KINDS[*k].1));
                    continue;
                };
                // The first menu is the same in the ribbon.
                let ribbon = p.ribbon.iter().any(|r| r == cells[2]) || p.path[0] == cells[2] && p.path[0] == programs[*k][0].path[0];
                let key = |cell: &str, of: &[String]| if cell.is_empty() { of.is_empty() } else { of.iter().any(|k| k == cell) };
                if cells.len() != 5 || !ribbon || !key(cells[3], &p.keys[0]) || !key(cells[4], &p.keys[1]) {
                    wrong.push(format!("{file}, {}: {line}\n    ribbon: {}; keys: {} | {}", KINDS[*k].1, p.ribbon.join(", "), p.keys[0].join(" "), p.keys[1].join(" ")));
                }
            }
        }
        assert!(rows > 40, "{file}: {rows} rows");
    }
    set_global(Lang::Es);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
/// "None" and "Random" are in the list, and are not kinds.
#[test]
fn as_many_transitions_as_it_says() {
    let n = presentation::transition::KINDS.len() - 2;
    for (file, says) in [("docs/features.md", "kinds of transition ("), ("docs/features.es.md", "tipos de transición ("), ("README.md", "transitions, "), ("README.es.md", "transiciones, ")] {
        let t = std::fs::read_to_string(format!("{}/../../{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        assert!(t.contains(&format!(" {n} {says}")), "{file}: they are {n}");
    }
}
/// `PLACES=file cargo test -p app list_places -- --ignored` writes where everything is.
#[test]
#[ignore = "it writes a list to look at"]
fn list_places() {
    let mut o = String::new();
    for l in [Lang::En, Lang::Es] {
        set_global(l);
        for (k, kind) in KINDS.iter().enumerate() {
            for p in program(k) {
                o += &format!("{}\t{}\t{}\t{}\t{}\t{}\n", l.code(), kind.1, p.path.join(" > "), p.ribbon.join(", "), p.keys[0].join(" "), p.keys[1].join(" "));
            }
        }
    }
    set_global(Lang::Es);
    std::fs::write(std::env::var_os("PLACES").unwrap(), o).unwrap();
}
