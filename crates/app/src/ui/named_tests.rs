//! Everything that can be pressed or typed in, as a screen reader gets it: with a name, in the
//! language of the program, with what it is and how it is, and somewhere in the window. In every
//! dialog, panel, menu, list and tab of the ribbon that the orders of the four programs open.
use super::*;
use accesskit::{Action as Ax, Node, Role};

/// The language it is looked at in: one with few words like the Spanish ones.
const READ: Lang = Lang::Pl;
/// Words of the documents that are also of the interface.
const DATA: [&str; 4] = ["Hoja1", "Fecha", "Estadísticas", "Título 1"];
const SIZE: (usize, usize) = (1180, 900);

/// What is wrong with a control.
fn wrong_with(n: &Node) -> Vec<String> {
    let mut v = vec![];
    let name = n.label().unwrap_or_default();
    let field = matches!(n.role(), Role::TextInput | Role::MultilineTextInput | Role::SearchInput | Role::PasswordInput);
    let list = matches!(n.role(), Role::ListBox);
    // What is in the document goes with it: it may be out of view.
    let inside = n.supports_action(Ax::ShowContextMenu);
    let does = [Ax::Click, Ax::Focus, Ax::SetValue].iter().any(|a| n.supports_action(*a));
    if !does && !list {
        return v;
    }
    if name.trim().is_empty() || name == lang::tr("Campo de texto") && n.role() == Role::TextInput {
        v.push("no name".into());
    }
    // What it is and what it has now go together.
    for s in std::iter::once(name).chain(name.split(": ")) {
        if !inside && lang::is_known(s) && lang::tr(s) != s && !WRITTEN.contains(&s) && !DATA.contains(&s) {
            v.push("not translated".into());
            break;
        }
    }
    match n.bounds() {
        None => v.push("nowhere".into()),
        Some(_) if inside => {}
        Some(b) if b.x1 - b.x0 < 1. || b.y1 - b.y0 < 1. => v.push("without a size".into()),
        Some(b) if b.x0 < -1. || b.y0 < -1. || b.x1 > SIZE.0 as f64 + 1. || b.y1 > SIZE.1 as f64 + 1. => v.push(format!("outside the window, {b:?}")),
        _ => {}
    }
    let state = match n.role() {
        Role::CheckBox | Role::RadioButton | Role::MenuItemCheckBox => n.toggled().is_some(),
        Role::ListBoxOption | Role::Tab => n.is_selected().is_some(),
        _ => true,
    };
    if !state {
        v.push("without its state".into());
    }
    if field && !inside && n.value().is_none() && n.children().is_empty() {
        v.push("without its value".into());
    }
    v
}

/// Two things to press or type in, side by side, with the same name: nobody can tell one from the other. A button that opens a list is told
/// from the one that does something, and from the field where the same is typed; so is the field of an option from the option.
fn same_names(nodes: &[(accesskit::NodeId, Node)], areas: &[(Rect, Action)]) -> Vec<String> {
    let by: HashMap<_, _> = nodes.iter().map(|(i, n)| (*i, n)).collect();
    let mut v = vec![];
    for (_, p) in nodes {
        let mut seen: Vec<(&str, Role, bool, Option<Action>)> = vec![];
        let option = |r: Role| matches!(r, Role::RadioButton | Role::CheckBox);
        let field = |r: Role| r == Role::TextInput;
        for n in p.children().iter().filter_map(|c| by.get(c)) {
            if n.supports_action(Ax::ShowContextMenu) || !n.supports_action(Ax::Click) || matches!(n.role(), Role::ListBoxOption | Role::Cell | Role::Group) {
                continue;
            }
            let name = n.label().unwrap_or_default();
            let (role, opens) = (n.role(), n.has_popup().is_some());
            let of = n.bounds().and_then(|b| areas.iter().rev().find(|z| (z.0[0] as f64 - b.x0).abs() < 1. && (z.0[1] as f64 - b.y0).abs() < 1.)).map(|z| z.1);
            // What does the same can be in two places.
            if let Some(s) = seen.iter().find(|s| s.0 == name && s.2 == opens && (of.is_none() || s.3 != of) && !(option(s.1) && field(role) || option(role) && field(s.1))) {
                v.push(format!("the same name: {name:?}, {:?} {:?} and {role:?} {of:?}", s.1, s.3));
            }
            seen.push((name, role, opens, of));
        }
    }
    v
}

impl Walk {
    /// What is wrong with what a screen reader gets of what is on screen.
    pub(super) fn named(&mut self, out: &mut Vec<String>) {
        // The samples of the styles in a ribbon behind a dialog are painted, and cannot be pressed.
        let ribbon = self.app.has_ribbon() && self.app.covered();
        let behind = |d: &str| ribbon && d.rsplit(',').next().and_then(|y| y.parse::<f32>().ok()).is_some_and(|y| y < 160.);
        out.extend(self.untold().into_iter().filter(|(_, d)| !behind(d)).map(|(k, d)| format!("{k}: {d}")));
        crate::a11y::set_on(true);
        self.paint(1.);
        let t = self.app.access_tree();
        crate::a11y::set_on(false);
        let by: HashMap<_, _> = t.nodes.iter().map(|(i, n)| (*i, n)).collect();
        if !by.contains_key(&t.focus) {
            out.push("the focus is on nothing".into());
        }
        out.extend(same_names(&t.nodes, &self.app.areas));
        for (_, n) in &t.nodes {
            // What is off in a menu is told, and has no place to press.
            if n.is_disabled() {
                continue;
            }
            out.extend(wrong_with(n).into_iter().map(|w| format!("{w}: {:?} {:?}", n.role(), n.label().unwrap_or_default())));
            if n.role() == Role::ListBox {
                let on = n.children().iter().filter(|c| by.get(c).is_some_and(|c| c.is_selected() == Some(true))).count();
                if on > 1 {
                    out.push(format!("{on} chosen in the list {:?}", n.label()));
                }
            }
        }
    }
}

impl Walk {
    /// What can be pressed beside the document and F6, Tab and the arrows do not get to.
    fn out_of_reach(&mut self, tried: &mut HashSet<String>) -> Vec<String> {
        let key = |w: &mut Walk, k| {
            w.app.key(k, Mods::default(), None);
            w.settle();
        };
        // Those that the panels have, but for the document itself.
        let c = self.app.content;
        let bottom = self.size.1 as f32 - 40.;
        // Over it: those of finding.
        let find = |a: Action| matches!(a, Action::TextField(FieldId::Search | FieldId::ReplaceField) | Action::ReplaceField | Action::Replace(_) | Action::Next(_) | Action::CloseSearch | Action::Herr(_));
        let shown: Vec<Action> = self.app.areas.iter().filter(|z| z.0[1] > c[1] - 1. && z.0[1] + z.0[3] < bottom && (find(z.1) || z.0[0] >= c[0] + c[2] - 1. || z.0[0] + z.0[2] <= c[0] + 1.) && !access::ignored(z.1)).map(|z| z.1).collect();
        // The rulers are for the mouse: what they do has a dialog.
        let shown: Vec<Action> = shown.into_iter().filter(|a| !matches!(a, Action::Side(_) | Action::WriterLayout(writer_layout::Am::Ruler(_))) && !tried.contains(&ring::kind(*a))).collect();
        tried.extend(shown.iter().map(|a| ring::kind(*a)));
        if shown.is_empty() {
            return vec![];
        }
        // From the document, and not from the field that an order leaves the keyboard in.
        for _ in 0..9 {
            if self.app.focus.is_some() || self.app.access.pane.is_some() {
                key(self, Key::F6);
            }
        }
        let mut seen: Vec<Action> = vec![];
        for _ in 0..9 {
            key(self, Key::F6);
            let Some((_, first)) = self.app.access.pane else {
                if self.app.in_side_panel() {
                    continue;
                }
                break;
            };
            seen.push(first);
            for _ in 0..80 {
                key(self, Key::Tab);
                match self.app.access.pane {
                    Some((_, a)) if a != first => seen.push(a),
                    _ => break,
                }
            }
        }
        shown.into_iter().filter(|a| !seen.contains(a)).map(|a| format!("{a:?}")).collect()
    }
}

/// What somebody who has used the programs for years keeps of their own: without it, its lists are empty where the tests run, and nobody
/// sees what they paint. In a folder of the test, which goes with it.
pub(super) struct Kept(testdir::TempDir);
impl Drop for Kept {
    fn drop(&mut self) {
        crate::settings::HERE.set(None);
        my_bars::put_lines("");
    }
}
impl Kept {
    pub(super) fn nothing() -> Kept {
        let d = testdir::TempDir::new("kept");
        // What is typed stays as it is typed.
        std::fs::write(d.join("ortografia"), "autocorreccion=no\n").unwrap();
        crate::settings::HERE.set(Some(d.to_path_buf()));
        Kept(d)
    }
    pub(super) fn a_lot() -> Kept {
        let k = Kept::nothing();
        let write = |n: &str, s: &str| std::fs::write(k.0.join(n), s).unwrap();
        // More than fit in their lists. The files are not there but for some.
        let (mut recent, mut pinned) = (String::new(), String::new());
        for (i, ext) in ["docx", "xlsx", "pptx", "odg"].into_iter().enumerate() {
            for n in 0..12 {
                let p = k.0.join(format!("kept {n}.{ext}"));
                if n % 3 == 0 {
                    std::fs::write(&p, "").unwrap();
                }
                let line = format!("{}\t{}\n", 1_700_000_000 + i * 100 + n, p.display());
                recent += &line;
                if n < 3 {
                    pinned += &line;
                }
            }
        }
        write("recent", &recent);
        write("pinned", &pinned);
        // Enough for a row of them to be cut at the bottom, whatever the window.
        std::fs::create_dir(k.0.join("Templates")).unwrap();
        for ext in ["dotx", "xltx", "potx", "otg"] {
            (0..23).for_each(|n| write(&format!("Templates/Mine {n}.{ext}"), ""));
        }
        write("autotext.txt", &(0..20).map(|n| format!("Mine {n}\u{1f}m{n}\t<p>What it puts {n}</p>\n")).collect::<String>());
        write("dictionary.txt", &(0..30).map(|n| format!("wordy{}\n", char::from(b'a' + n % 26))).collect::<String>());
        std::fs::create_dir(k.0.join("art")).unwrap();
        (0..30).for_each(|n| std::fs::write(k.0.join(format!("art/mine {n}.png")), include_bytes!("../../tests/fixtures/thumbnail.png")).unwrap());
        let mut s = crate::settings::Settings::default();
        s.set("fuentes_recientes", "Carlito|Caladea");
        s.set("colores_recientes", "#112233|#445566|#778899");
        s.set("caracteres_recientes", "€©");
        s.set("galeria_carpeta_00", k.0.join("art").display().to_string());
        s.set("atajo_01", "todos|Ctrl+Mayús+F9|Print");
        s.save(&k.0.join("ajustes")).unwrap();
        my_bars::put_lines(&["writer", "calc", "impress", "draw"].map(|p| format!("[{p}]\nquick=Save\nquick=Print\ntab=Mine\ngroup=propio::Mine/One\norder=Print\norder=Save\n")).concat());
        k
    }
}

fn all_named(starts: &[Start], least: usize) {
    named_with(starts, least, &Kept::a_lot());
}
fn named_with(starts: &[Start], least: usize, _: &Kept) {
    let only = std::env::var("NAMED").unwrap_or_default();
    lang::set_global(READ);
    let (mut panels, mut wrong_panels) = (HashSet::<String>::new(), vec![]);
    let (mut opened, mut known, mut wrong, mut screens) = (HashSet::<String>::new(), HashSet::<String>::new(), vec![], 0);
    for &(name, make) in starts {
        let mut w = Walk::new(make, SIZE, false);
        let mut told = |w: &mut Walk, what: &str, screens: &mut usize| {
            let mut v = vec![];
            w.named(&mut v);
            *screens += 1;
            wrong.extend(v.into_iter().filter(|e| known.insert(e.clone())).map(|e| format!("[{name}] {what}: {e}")));
        };
        told(&mut w, "window", &mut screens);
        for (order, a) in w.orders() {
            let s = format!("{a:?}");
            if ["Libreoffice", "Quit", "Close", "Theme"].iter().any(|x| s.starts_with(x)) || opened.contains(&s) || !order.contains(&only) {
                continue;
            }
            let areas = w.app.areas.len();
            w.app.open_without_button(a);
            w.settle();
            if !w.app.modal() && w.app.picker.open.is_none() {
                wrong_panels.extend(w.out_of_reach(&mut panels).into_iter().map(|e| format!("[{name}] {order}: no key gets to {e}")));
            }
            if w.app.modal() || w.app.areas.len() != areas {
                opened.insert(s);
                told(&mut w, &order, &mut screens);
            }
            w.close_all();
            if w.app.modal() || w.app.tabs.len() != 1 || w.app.areas.len() != areas {
                w = Walk::new(make, SIZE, false);
            }
        }
    }
    lang::set_global(Lang::Es);
    wrong.extend(wrong_panels);
    eprintln!("{screens} screens");
    assert!(!only.is_empty() || screens >= least, "{screens}");
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
/// The same where nothing was kept, as after installing it.
#[test]
fn with_nothing_kept_it_is_named() {
    for s in [orders_text::STARTS[0], orders_text::STARTS[4], orders::STARTS[0], orders::STARTS[11]] {
        named_with(&[s], 10, &Kept::nothing());
    }
}
/// What was left by a program that ended badly, which no order opens.
#[test]
fn the_copies_to_recover_are_named() {
    lang::set_global(READ);
    let _kept = Kept::nothing();
    let mut w = Walk::new(orders_text::STARTS[0].1, SIZE, false);
    let d = testdir::TempDir::new("copies");
    let mut from = crate::recovery::Store::with_pid(d.to_path_buf(), 0x3FFF_FFF0, 1);
    for i in 0..9 {
        let info = crate::recovery::Info { path: if i % 2 == 0 { d.join(format!("Mine {i}.docx")) } else { PathBuf::new() }, title: format!("Mine {i}.docx"), ext: "docx".into(), date: 1_700_000_000, ..Default::default() };
        from.save(i, info, vec![1]);
    }
    from.wait(std::time::Duration::from_secs(30));
    w.app.start_recovery_with(crate::recovery::Store::new(d.to_path_buf()));
    assert!(w.app.modal());
    let mut wrong = vec![];
    w.named(&mut wrong);
    lang::set_global(Lang::Es);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
/// The versions kept in a file, and the printers there are, with their lists open.
#[cfg(unix)]
#[test]
fn versions_and_printers_are_named() {
    lang::set_global(READ);
    let kept = Kept::nothing();
    let mut wrong = vec![];
    let mut w = Walk::new(orders_text::STARTS[0].1, SIZE, false);
    let versions = Action::Shared(shared::Cmd::File(shared::files::Op::Versions));
    w.app.save_to(w.app.tabs[0].id, kept.0.join("mine.odt"));
    for n in ["one", "two"] {
        w.app.open_without_button(versions);
        w.typed(&format!("{n}\n"));
    }
    w.app.open_without_button(versions);
    w.settle();
    assert!(w.app.dialog.is_some());
    w.named(&mut wrong);
    w.close_all();
    // The programs that print are false ones.
    w.app.imp.programs = printer::tests::fake_programs("named", "Vieja\\nLaser\\n", "Laser").1;
    w.app.open_without_button(Action::Print);
    w.settle();
    assert!(w.app.imp.dialog.is_some());
    w.named(&mut wrong);
    for _ in 0..3 {
        // Its lists, the one of the printers among them.
        w.app.key(Key::Char(' '), Mods::default(), None);
        w.settle();
        w.named(&mut wrong);
        if w.app.menu.take().is_none() {
            break;
        }
        w.tab(false);
    }
    w.close_all();
    lang::set_global(Lang::Es);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
#[test]
fn all_of_a_text_is_named() {
    all_named(&orders_text::STARTS[..4], 10);
}
#[test]
fn all_of_a_sheet_is_named() {
    all_named(&orders_text::STARTS[4..9], 10);
}
#[test]
fn all_of_slides_is_named() {
    all_named(&orders::STARTS[..11], 10);
}
#[test]
fn all_of_a_drawing_is_named() {
    all_named(&orders::STARTS[11..], 10);
}
