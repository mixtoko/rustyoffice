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
        let shown: Vec<Action> = self.app.areas.iter().filter(|z| z.0[1] > c[1] - 1. && z.0[1] + z.0[3] < bottom && (z.0[0] >= c[0] + c[2] - 1. || z.0[0] + z.0[2] <= c[0] + 1.) && !access::ignored(z.1)).map(|z| z.1).collect();
        // The rulers are for the mouse: what they do has a dialog.
        let shown: Vec<Action> = shown.into_iter().filter(|a| !matches!(a, Action::Side(_) | Action::TextField(_) | Action::WriterLayout(writer_layout::Am::Ruler(_))) && !tried.contains(&ring::kind(*a))).collect();
        tried.extend(shown.iter().map(|a| ring::kind(*a)));
        if shown.is_empty() {
            return vec![];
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

fn all_named(starts: &[Start], least: usize) {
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
