//! The orders that can go in a bar: those of the menus of a program, the submenus, and those that
//! only the ribbon has. Each has a name that does not depend on where it is nor on the language.
use super::*;
use crate::ui::impress::at_hand::{at_hand, AtHand};
use ribbon::icons as ic;
use ribbon::{Entry, Item, Mini, Op as Rib};

/// Names that changed, with the one they have now; empty if there is no such order any more.
const RENAMED: &[(&str, &str)] = &[("WriterLayout(PageXOfY)", "Ribbon(Part(PageOf))")];

pub struct Known {
    pub order: Action,
    /// How it is written in the file.
    pub key: String,
    /// Its name in Spanish, with its context, and the menu it is in, or the tab. Without a name, that of its button.
    pub name: &'static str,
    pub menu: &'static str,
    pub icon: Icon,
    /// Its row in the menus, to know whether it can be done.
    pub row: Option<menus::Found>,
}
impl Known {
    /// In the language of the interface.
    pub fn title(&self) -> &'static str {
        if self.name.is_empty() { crate::lang::tr(access::tooltip(self.order)) } else { menus::named(self.name) }
    }
}

/// The icons that the ribbon does not have, because these are in its file menu.
const MORE_ICONS: &[(Action, Icon)] = &[
    (Action::NewCustom, ic::BLANK),
    (Action::Open, ic::OPEN),
    (Action::Save, ic::SAVE),
    (Action::SaveAs, ic::SAVE_AS),
    (Action::Print, ic::PRINTER),
    (Action::ExportPdf, ic::PDF),
    (Action::Shared(shared::Cmd::Mail), ic::ENVELOPE),
    (Action::Undo, ic::UNDO),
    (Action::Redo, ic::REDO),
    (Action::CloseCurrent, ic::REJECT),
    (Action::FontsMenu, ic::CASES),
    (Action::MenuSize, ic::BIGGER),
    (Action::Common(common::Op::Preferences), ic::GEAR),
    (Action::Shared(shared::Cmd::Palette), ic::FIND),
];

/// Every icon of the ribbon with what it is for: an order, or the path of a submenu.
fn icons() -> Vec<(Result<Action, &'static str>, Icon)> {
    let mut v: Vec<(Result<Action, &'static str>, Icon)> = MORE_ICONS.iter().map(|x| (Ok(x.0), x.1)).collect();
    let mut say = |what: Result<Action, &'static str>, icon: Icon| {
        if !v.iter().any(|x| x.0 == what) {
            v.push((what, icon));
        }
    };
    for g in KINDS.iter().flat_map(|k| places::tabs(*k)).flat_map(|t| t.groups) {
        for i in g.items {
            match *i {
                Item::Big(ic, _, a) | Item::Small(ic, _, a) | Item::Both(ic, _, a, _) | Item::SmallBoth(ic, _, a, _) => say(Ok(menus::whole(a)), ic),
                Item::BigList(ic, _, v) | Item::SmallList(ic, _, v) => {
                    if let Some(p) = only_path(v) {
                        say(Err(p), ic);
                    }
                }
                Item::Two(a, b) => {
                    for m in a.iter().chain(b) {
                        match *m {
                            Mini::Icon(ic, a) | Mini::Named(ic, _, a) | Mini::Both(ic, a, _) => say(Ok(menus::whole(a)), ic),
                            Mini::Spare(ic, a) if !ic.is_empty() => say(Ok(menus::whole(a)), ic),
                            Mini::List(ic, _, v) => {
                                if let Some(p) = only_path(v) {
                                    say(Err(p), ic);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Item::Styles | Item::Gallery(..) | Item::Tables(..) | Item::Quick(_) => {}
            }
        }
    }
    v
}
/// The submenu that a list is, if it is one and nothing else.
pub fn only_path(v: &'static [Entry]) -> Option<&'static str> {
    match v {
        [Entry::Inside(p) | Entry::Under(p)] => Some(p),
        _ => None,
    }
}
/// The orders of the ribbon that the menus may not have, with the name it gives them and the tab.
fn in_ribbon(k: Kind) -> Vec<(&'static str, &'static str, Action)> {
    let mut all = vec![];
    let list = |l: &'static [Entry], v: &mut Vec<(&'static str, Action)>| {
        for e in l {
            match *e {
                Entry::Order(a) => v.push(("", a)),
                Entry::Named(s, a) => v.push((s, a)),
                _ => {}
            }
        }
    };
    for (tab, g) in places::tabs(k).iter().flat_map(|t| t.groups.iter().map(move |g| (t.name, g))) {
        let mut v = vec![];
        v.extend(g.corner.map(|a| ("", a)));
        for i in g.items {
            match *i {
                Item::Big(_, s, a) | Item::Small(_, s, a) => v.push((s, a)),
                Item::Both(_, s, a, l) | Item::SmallBoth(_, s, a, l) => {
                    v.push((s, a));
                    list(l, &mut v);
                }
                Item::BigList(_, _, l) | Item::SmallList(_, _, l) => list(l, &mut v),
                Item::Two(a, b) => {
                    for m in a.iter().chain(b) {
                        match *m {
                            Mini::Named(_, s, a) | Mini::Value(_, s, a) => v.push((s, a)),
                            Mini::Icon(_, a) | Mini::Letter(a) | Mini::Combo(_, a) | Mini::Spare(_, a) => v.push(("", a)),
                            Mini::List(_, _, l) => list(l, &mut v),
                            Mini::Both(_, a, l) => {
                                v.push(("", a));
                                list(l, &mut v);
                            }
                            Mini::Gap | Mini::Measure(..) => {}
                        }
                    }
                }
                Item::Styles => v.push(("", Action::StylesMenu)),
                Item::Gallery(a, _) => v.push(("", a)),
                Item::Tables(a) => v.push(("Estilo de tabla…", a)),
                Item::Quick(p) => v.push((if p { "Estilos de imagen" } else { "Estilos de forma" }, at_hand(AtHand::Looks(p)))),
            }
        }
        all.extend(v.into_iter().map(|(s, a)| (s, tab, a)));
    }
    all
}

/// The orders of a program, in the order of its menus.
pub fn catalog(k: Kind) -> &'static [Known] {
    static MADE: [OnceLock<Vec<Known>>; 4] = [const { OnceLock::new() }; 4];
    MADE.get(k as usize).map_or(&[], |m| m.get_or_init(|| made(k)))
}
fn made(k: Kind) -> Vec<Known> {
    let icons = icons();
    let icon = |what: Result<Action, &str>| icons.iter().find(|x| x.0 == what).map_or("", |x| x.1);
    let mut v: Vec<Known> = vec![];
    for (menu, path, a) in menus::placed_orders(k) {
        let row = match &path {
            Some(p) => menus::sub_of(k, p),
            None => menus::row_of(k, a),
        };
        let Some(row) = row else { continue };
        let known = v.iter().any(|x| x.order == a);
        let name = row.row.name().unwrap_or_default();
        if known || name.is_empty() && access::tooltip(a).is_empty() {
            continue;
        }
        let (key, icon) = match path {
            Some(p) => (format!(">{p}"), icon(Err(p.as_str()))),
            None => (format!("{a:?}"), icon(Ok(a))),
        };
        v.push(Known { order: a, key, name, menu, icon, row: Some(row) });
    }
    for (name, tab, a) in in_ribbon(k) {
        let a = menus::whole(a);
        // Those of a place in the ribbon, and not of an order.
        let placed = matches!(a, Action::Ribbon(Rib::ListMenu(..) | Rib::Group(_) | Rib::Tab(_) | Rib::Style(_)) | Action::Menus(_));
        if placed || v.iter().any(|x| x.order == a) || name.is_empty() && access::tooltip(a).is_empty() {
            continue;
        }
        v.push(Known { order: a, key: format!("{a:?}"), name, menu: tab, icon: icon(Ok(a)), row: None });
    }
    v
}
/// The place in the catalog of what a file says.
pub fn by_key(k: Kind, key: &str) -> Option<usize> {
    let key = RENAMED.iter().find(|r| r.0 == key).map_or(key, |r| r.1);
    catalog(k).iter().position(|x| x.key == key)
}
/// It is said that there is no such order any more.
#[cfg(test)]
pub fn is_gone(key: &str) -> bool {
    RENAMED.contains(&(key, ""))
}
/// That of an order, whatever sheet it is for.
pub fn by_order(k: Kind, a: Action) -> Option<usize> {
    let a = menus::whole(a);
    catalog(k).iter().position(|x| x.order == a)
}
/// The letters that stand for an order without an icon: those that begin its first two words.
pub fn letters_of(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let long: Vec<&str> = words.iter().copied().filter(|w| w.chars().count() > 3).collect();
    let v = if long.is_empty() { words } else { long };
    match &v[..] {
        [] => "·".into(),
        [w] => w.chars().take(2).collect(),
        [a, b, ..] => a.chars().take(1).chain(b.chars().take(1)).flat_map(char::to_uppercase).collect(),
    }
}
