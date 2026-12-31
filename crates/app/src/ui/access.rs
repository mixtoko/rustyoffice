//! What a screen reader sees of the window (AccessKit), made from what was painted last.
//!
//! Every button, menu entry and field of the interface leaves an area (`App::areas`) and draws
//! its text with `App::raw_label`; while an assistive technology listens, the painting also
//! notes those texts, check boxes and pressed buttons here. The tree is then made from them:
//! the tabs, the bars, the open menu or dialog (a modal layer starts at an area that covers the
//! whole window), the fields with their text and cursor, and the document (`doc`). Nothing of
//! this runs while no screen reader is on (`crate::a11y::on`).
use ooxml::light_sort::LightSort as _;
use super::data::DataAction;
use super::impress::side_panel::SideAct;
use super::*;
use accesskit::{Action as Ax, ActionData, ActionRequest, Affine, HasPopup, Live, Node, NodeId, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

mod doc;
mod keys;
pub(super) mod text;
#[cfg(test)]
mod tests;

pub(super) use keys::Pane;

// ---------- What painting notes ----------

struct Drawn {
    rect: Rect,
    s: String,
    size: f32,
    /// How many areas there were when it was drawn: which layer it belongs to.
    seq: usize,
}
#[derive(Default)]
struct Notes {
    /// Window size in logical pixels and scale.
    size: (f32, f32, f32),
    texts: Vec<Drawn>,
    /// Check boxes (and radio buttons): box, on, radio.
    checks: Vec<(Rect, bool, bool)>,
    /// Bar buttons that are pressed (bold, alignment…).
    pressed: Vec<(Rect, bool)>,
    /// Text of the fields drawn with a cursor, as shown.
    fields: Vec<(Rect, String)>,
    /// What is not seen in what a button has drawn: what it is, or its name.
    says: Vec<(Rect, Says)>,
}
impl Notes {
    /// The name that painting gave to what is at `r`.
    fn called(&self, r: Rect) -> Option<String> {
        self.says.iter().find_map(|x| if let Says::Name(s) = &x.1 { Some(s.clone()).filter(|_| x.0 == r) } else { None })
    }
}
/// What painting says of a button by where it is.
enum Says {
    Name(String),
    /// The row of a list, chosen or not.
    Row(bool),
    Tab(bool),
    /// It opens a list to choose from, and has what was chosen.
    Combo,
}
thread_local! {
    static NOTES: RefCell<Notes> = RefCell::default();
}
fn note(f: impl FnOnce(&mut Notes)) {
    if crate::a11y::on() {
        NOTES.with(|n| f(&mut n.borrow_mut()));
    }
}
/// A frame starts: what the last one noted is forgotten.
pub(crate) fn begin(aw: f32, ah: f32, e: f32) {
    note(|n| *n = Notes { size: (aw, ah, e), ..Default::default() });
}
/// Interface text drawn at `x` (left) and `y` (centre).
pub(crate) fn text(s: &str, x: f32, y: f32, w: f32, size: f32, seq: usize) {
    if s.trim().is_empty() {
        return;
    }
    note(|n| n.texts.push(Drawn { rect: [x, y - size * 0.6, w, size * 1.2], s: s.to_string(), size, seq }));
}
pub(super) fn check(q: Rect, on: bool, radio: bool) {
    note(|n| n.checks.push((q, on, radio)));
}
pub(super) fn pressed(c: Rect, on: bool) {
    note(|n| n.pressed.push((c, on)));
}
/// The name of a button that shows only a sign, or things that are not its name.
pub(super) fn named(c: Rect, s: &str) {
    note(|n| n.says.push((c, Says::Name(crate::lang::tr(s).to_string()))));
}
/// The same of a button that each thing of a list has: with the name of its own.
pub(super) fn named_of(c: Rect, s: &str, of: &str) {
    note(|n| n.says.push((c, Says::Name(format!("{}: {of}", crate::lang::tr(s))))));
}
pub(super) fn row(c: Rect, on: bool) {
    note(|n| n.says.push((c, Says::Row(on))));
}
pub(super) fn tab(c: Rect, on: bool) {
    note(|n| n.says.push((c, Says::Tab(on))));
}
pub(super) fn combo(c: Rect) {
    note(|n| n.says.push((c, Says::Combo)));
}
pub(super) fn field(bbox: Rect, s: &str) {
    note(|n| n.fields.push((bbox, s.to_string())));
}

/// What `f` paints is not said: it has the same as the bars, and comes by itself.
pub(super) fn unsaid<T>(f: impl FnOnce() -> T) -> T {
    let had = NOTES.with(|n| {
        let n = n.borrow();
        (n.texts.len(), n.checks.len(), n.pressed.len(), n.fields.len(), n.says.len())
    });
    let r = f();
    note(|n| {
        n.texts.truncate(had.0);
        n.checks.truncate(had.1);
        n.pressed.truncate(had.2);
        n.fields.truncate(had.3);
        n.says.truncate(had.4);
    });
    r
}

// ---------- The tree ----------

/// Fixed nodes.
const ROOT: NodeId = NodeId(1);
const TABS: NodeId = NodeId(2);
const TOP: NodeId = NodeId(3);
const FORMAT: NodeId = NodeId(4);
const FORMULA: NodeId = NodeId(5);
const FOOTER: NodeId = NodeId(7);
const LIVE: NodeId = NodeId(8);
const MENU: NodeId = NodeId(9);
const PROMPT: NodeId = NodeId(11);

/// What a node stands for, to act on it when a screen reader asks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Area(Rect),
    Field(FieldId, Rect),
    /// The document: the text, the active cell or the slide.
    Doc(Rect),
}

#[derive(Default)]
pub(super) struct State {
    targets: HashMap<NodeId, Target>,
    /// F6: the bar that has the keyboard and its button.
    pub pane: Option<(Pane, Action)>,
    /// The panels painted: which of the areas is the one under each (see `App::panel`).
    pub panels: Vec<usize>,
    /// Headings of the document being read: tab, version and outline level of each paragraph.
    headings: Option<(u64, Option<u64>, HashMap<u32, u8>)>,
}

/// Nodes being made.
pub(super) struct Builder {
    nodes: Vec<(NodeId, Node)>,
    used: HashSet<NodeId>,
    targets: HashMap<NodeId, Target>,
}
impl Builder {
    fn new() -> Builder {
        Builder { nodes: vec![], used: HashSet::new(), targets: HashMap::new() }
    }
    /// A node id from a key: the same key gives the same id from frame to frame, so a screen
    /// reader sees a change of focus only when the focus really moves.
    pub(super) fn id(&mut self, key: impl Hash) -> NodeId {
        let mut n = 0u32;
        loop {
            let mut h = DefaultHasher::new();
            (&key, n).hash(&mut h);
            let id = NodeId(h.finish() | 1 << 62);
            if self.used.insert(id) {
                return id;
            }
            n += 1;
        }
    }
    pub(super) fn add(&mut self, id: NodeId, n: Node) -> NodeId {
        self.used.insert(id);
        self.nodes.push((id, n));
        id
    }
    pub(super) fn target(&mut self, id: NodeId, t: Target) {
        self.targets.insert(id, t);
    }
}
pub(super) fn bounds(r: Rect) -> accesskit::Rect {
    accesskit::Rect::new(r[0] as f64, r[1] as f64, (r[0] + r[2]) as f64, (r[1] + r[3]) as f64)
}
fn centre(r: Rect) -> (f32, f32) {
    (r[0] + r[2] / 2., r[1] + r[3] / 2.)
}
/// Only a window with its title: the launcher's and any screen without a tree of its own.
pub fn window_only(title: &str) -> TreeUpdate {
    let mut n = Node::new(Role::Window);
    n.set_label(title);
    TreeUpdate { nodes: vec![(ROOT, n)], tree: Some(tree_info()), tree_id: TreeId::ROOT, focus: ROOT }
}
fn tree_info() -> TreeInfo {
    let mut t = TreeInfo::new(ROOT);
    t.toolkit_name = Some("RustyOffice".into());
    t.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
    t
}

thread_local! {
    /// What the nodes of the last `simple_tree` stand for.
    static SIMPLE: RefCell<HashMap<NodeId, Rect>> = RefCell::default();
}
/// The tree of a simple screen (the launcher): its buttons, named by the text drawn in them or
/// by `fallback`, and its other texts. `focus` is the index of the area with the keyboard.
pub(crate) fn simple_tree(title: &str, areas: &[(Rect, String)], focus: Option<usize>) -> TreeUpdate {
    let notes = NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()));
    let mut b = Builder::new();
    let mut used = HashSet::new();
    let mut items: Vec<(Rect, NodeId)> = vec![];
    let mut targets = HashMap::new();
    let mut focus_id = ROOT;
    for (k, (r, fallback)) in areas.iter().enumerate() {
        // Texts inside it, but not inside a smaller area that is also inside it (a row's ×).
        let inner: Vec<usize> = (0..notes.texts.len())
            .filter(|&t| {
                let (x, y) = centre(notes.texts[t].rect);
                crate::inside(*r, x, y) && !areas.iter().any(|(q, _)| q != r && q[2] * q[3] < r[2] * r[3] && crate::inside(*q, x, y))
            })
            .collect();
        let name = plain(&inner.iter().map(|&t| notes.texts[t].s.as_str()).collect::<Vec<_>>().join(" "));
        let name = if name.is_empty() { plain(fallback) } else { name };
        if name.is_empty() {
            continue;
        }
        used.extend(inner);
        let mut n = Node::new(Role::Button);
        n.set_label(name);
        n.set_bounds(bounds(*r));
        n.add_action(Ax::Click);
        let id = b.id(("simple", k));
        targets.insert(id, *r);
        if focus == Some(k) {
            focus_id = id;
        }
        items.push((*r, b.add(id, n)));
    }
    for (t, d) in notes.texts.iter().enumerate() {
        if !used.contains(&t) {
            let mut n = Node::new(Role::Label);
            n.set_value(plain(&d.s));
            n.set_bounds(bounds(d.rect));
            let id = b.id(("label", &d.s, d.rect[0] as i32, d.rect[1] as i32));
            items.push((d.rect, b.add(id, n)));
        }
    }
    items.light_sort_by(|p, q| ((p.0[1] / 8.) as i32, p.0[0]).partial_cmp(&((q.0[1] / 8.) as i32, q.0[0])).unwrap_or(std::cmp::Ordering::Equal));
    let mut root = Node::new(Role::Window);
    root.set_label(title);
    root.set_transform(Affine::scale(notes.size.2.max(0.1) as f64));
    root.set_children(items.iter().map(|x| x.1).collect::<Vec<_>>());
    b.add(ROOT, root);
    SIMPLE.with(|s| *s.borrow_mut() = targets);
    TreeUpdate { nodes: b.nodes, tree: Some(tree_info()), tree_id: TreeId::ROOT, focus: focus_id }
}
/// Where to click for a request on a node of the last `simple_tree`.
pub(crate) fn simple_target(r: &ActionRequest) -> Option<(f32, f32)> {
    matches!(r.action, Ax::Click | Ax::Focus).then_some(())?;
    SIMPLE.with(|s| s.borrow().get(&r.target_node).map(|c| centre(*c)))
}

/// What a screen reader is not told of what was painted last: buttons without a name, and texts at these places.
#[cfg(test)]
pub(super) fn untold(app: &mut App, painted: &[(f32, f32, String)]) -> Vec<(&'static str, String)> {
    let (aw, ah, _) = NOTES.with(|n| n.borrow().size);
    let said: Vec<(f32, String)> = NOTES.with(|n| n.borrow().texts.iter().map(|t| (t.rect[0], t.s.clone())).chain(n.borrow().fields.iter().map(|f| (f.0[0], f.1.clone()))).collect());
    let menu = app.prompt.is_some() || app.menu.is_some();
    app.access_tree();
    let told: Vec<Rect> = app.access.targets.values().map(|t| match t {
        Target::Area(r) | Target::Field(_, r) | Target::Doc(r) => *r,
    }).collect();
    // Of the drawings: the sign of a formula, the sample of the hyphens and the series and categories of a chart being made.
    // And the title in the sample of a design.
    let title = crate::lang::tr("Título");
    let drawing = |s: &str| s == title || s.starts_with("Categoría ") || ["fx", "ab"].contains(&s) || s.starts_with("Serie ") || s.starts_with("Seria ");
    // Those of the picture of a button are known by its name.
    let texts = painted.iter().filter(|(x, y, _)| !told.iter().any(|r| crate::inside(*r, *x + 1., *y - 3.))).filter(|(x, _, s)| !symbolic(s) && !drawing(s) && !said.iter().any(|(a, t)| (a - x).abs() < 40. && (t == s || t.contains(s.trim_end_matches('…')))));
    let mut v: Vec<(&'static str, String)> = texts.map(|(x, y, s)| ("text not told", format!("{s:?} at {x:.0},{y:.0}"))).collect();
    // A question and a menu are told from what they are made of, not from their buttons.
    if menu {
        return v;
    }
    let mut seen: Vec<Action> = vec![];
    for (r, a) in app.areas.iter().filter(|z| !ignored(z.1)) {
        let backdrop = r[0] <= 0. && r[1] <= 0. && r[2] >= aw && r[3] >= ah;
        if !backdrop && !seen.contains(a) && !told.contains(r) {
            v.push(("button without a name", format!("{a:?} {r:?}")));
        }
        seen.push(*a);
    }
    v
}

/// Areas that are not controls: the backdrops of dialogs and menus, the scroll bars.
pub(super) fn ignored(a: Action) -> bool {
    // The arrows of a number are its own up and down.
    matches!(a, Action::Bar(_) | Action::CloseMenu | Action::Data(DataAction::Focus(u8::MAX)) | Action::MenuOff | Action::Side(SideAct::Spin(..)) | Action::Shared(shared::Cmd::Divider)) || format!("{a:?}").contains("Nothing")
}
/// What a button is called: its tooltip, or what it does when it shows only a symbol.
pub(super) fn tooltip(a: Action) -> &'static str {
    match a {
        Action::Impress(op) => super::impress::op_help(op),
        Action::Side(o) => App::side_said(o),
        Action::NewSheet => "Insertar hoja",
        Action::Size(-1) => "Letra más pequeña",
        Action::Dialog(dialog::Act::Name(c)) if format!("{c:?}") == "Rect" => "Cuadro de nombre",
        Action::Dialog(dialog::Act::Name(c)) if format!("{c:?}") == "Menu" => "Nombres",
        Action::Dialog(dialog::Act::Cuts(..)) => "Cortes sobre las primeras líneas",
        Action::Shared(shared::Cmd::Zoom(_)) => "Zoom",
        Action::Shared(shared::Cmd::Aloud(o)) => shared::aloud::help(o),
        Action::Close(_) => "Cerrar",
        Action::CloseSearch => "Cerrar la búsqueda",
        Action::Help(help::Ay::Warning(crate::support::Piece::Close)) => "Cerrar",
        Action::Next(1) => "Siguiente",
        Action::Next(_) => "Anterior",
        Action::Zoom(1) => "Ampliar",
        Action::Zoom(_) => "Reducir",
        Action::Fit => "Ajustar a la ventana",
        Action::ScrollSheetTabs(d) if d < 0 => "Hojas anteriores",
        Action::ScrollSheetTabs(_) => "Hojas siguientes",
        a if a == super::calc_more::order(super::calc_more::More::Quick(super::calc_quick::Quick::AsText)) => "Número guardado como texto",
        a => super::bar::help(a),
    }
}
/// A text that says nothing by itself: «+», «%», «N», «,0−».
fn symbolic(s: &str) -> bool {
    s.chars().count() <= 1 || !s.chars().any(char::is_alphabetic) && !s.chars().all(|c| c.is_ascii_digit())
}
/// The text left of a control on its row, or just above it: what names it.
fn label_for(notes: &Notes, texts: &[usize], r: Rect) -> Option<usize> {
    let left = texts.iter().copied().filter(|&t| {
        let d = notes.texts[t].rect;
        let y = d[1] + d[3] / 2.;
        y >= r[1] && y <= r[1] + r[3] && d[0] + d[2] <= r[0] + 2. && d[0] + d[2] > r[0] - 260.
    }).max_by(|p, q| (notes.texts[*p].rect[0]).total_cmp(&notes.texts[*q].rect[0]));
    left.or_else(|| texts.iter().copied().filter(|&t| {
        let d = notes.texts[t].rect;
        d[1] + d[3] <= r[1] + 2. && d[1] + d[3] > r[1] - 30. && d[0] < r[0] + r[2] && d[0] + d[2] > r[0]
    }).last())
}
/// What a button without any text is called: one that is a picture, a colour or a box to drop things in.
fn shown_only(a: Action, r: Rect, notes: &Notes, texts: &[usize]) -> String {
    // Those of the panel beside the slide are as those of a dialog.
    let a = if let Action::Side(SideAct::In(_, x)) = a { Action::Dialog(x) } else { a };
    let said = match a {
        Action::Herr(tools::Hr::Character(c)) => return c.to_string(),
        Action::EquationPiece(i) => return equation::piece(i).into(),
        Action::Common(common::Op::Builtin(i)) => crate::templates::BUILTIN.get(i as usize).map_or("", |p| p.name),
        Action::Dialog(dialog::Act::Open(dialog::Open::FunctionWizard)) => "Asistente de funciones",
        Action::Dialog(dialog::Act::Board) => "Vista previa",
        // The last one of a panel may be cut at the bottom, over the middle of its text.
        Action::Dialog(dialog::Act::Toggle(_)) => {
            let cut = |t: &&Drawn| t.rect[0] >= r[0] && t.rect[0] < r[0] + r[2] && t.rect[1] < r[1] + r[3] && t.rect[1] + t.rect[3] > r[1];
            return texts.iter().map(|&t| &notes.texts[t]).find(cut).map(|t| plain(&t.s)).unwrap_or_default();
        }
        Action::Dialog(dialog::Act::Palette(_) | dialog::Act::Combo(..) | dialog::Act::DropDown(_)) | Action::Data(_) => match before(notes, texts, r) {
            Some(s) => return s,
            None if matches!(a, Action::Dialog(dialog::Act::Combo(_, picker::Kind::Font))) => "Fuente",
            None => "",
        },
        Action::Ribbon(ribbon::Op::Fold) => "Contraer la cinta",
        Action::Shared(shared::Cmd::Palette) => "Buscar una orden",
        Action::Shared(shared::Cmd::FullScreen) => "Salir de pantalla completa",
        Action::PrintDialog(print::Press::Nearer) => "Ampliar",
        Action::Picker(picker::Op::Spectrum) => "Colores",
        // The cross of a panel does what its order does.
        Action::ObjectsPane(super::objects_pane::Pane::Toggle) => "Cerrar",
        Action::Spell(_) | Action::WriterLayout(_) => "Cerrar",
        a => match format!("{a:?}") {
            a if a.contains("Object(Properties)") || a.contains("Object(Pane)") => "Cerrar",
            _ => "",
        },
    };
    crate::lang::tr(said).into()
}
/// Buttons that stay pressed while what they do is on.
fn toggles(a: Action) -> bool {
    matches!(a, Action::Bold | Action::Italic | Action::Underline | Action::Strike | Action::HAlign(_) | Action::ListText(_) | Action::WrapText | Action::Merge | Action::Herr(tools::Hr::Choice(_) | tools::Hr::FindAll) | Action::VAlign(_) | Action::Letters(super::letters::Op::Position(_)) | Action::WriterLayout(writer_layout::Am::Marks | writer_layout::Am::Direction(_)) | Action::Shared(shared::Cmd::FindFormat | shared::Cmd::NewFormat))
}
fn opens_menu(a: Action) -> bool {
    matches!(a, Action::Ribbon(ribbon::Op::Part(ribbon::parts::Part::Slides(h))) if impress::at_hand::drops(h)) || matches!(a, Action::Menus(menus::Go::Top(_) | menus::Go::Sub(..) | menus::Go::More) | Action::FileMenu | Action::StylesMenu | Action::FontsMenu | Action::MenuSize | Action::MenuColor(_) | Action::BordersMenu | Action::ChartMenu | Action::FormatMenu | Action::LineSpacingMenu | Action::InsertMenu | Action::TableMenu | Action::PageMenu | Action::RecentMenu(_)) || format!("{a:?}").contains("Menu")
}
/// The text beside or over a control; if there is none so near, the one before it on its row.
fn before(notes: &Notes, names: &[usize], r: Rect) -> Option<String> {
    let row = || names.iter().copied().filter(|&t| {
        let d = notes.texts[t].rect;
        let y = d[1] + d[3] / 2.;
        y >= r[1] && y <= r[1] + r[3] && d[0] + d[2] <= r[0] + 2.
    }).max_by(|p, q| notes.texts[*p].rect[0].total_cmp(&notes.texts[*q].rect[0]));
    let said = |t: Option<usize>| t.map(|t| plain(&notes.texts[t].s)).filter(|s| !s.is_empty());
    said(label_for(notes, names, r)).or_else(|| said(row()))
}
fn plain(s: &str) -> String {
    s.replace(['▾', '✓'], "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A layer of the window: everything, or a dialog or menu over it.
struct Layer {
    /// Its areas (indices into `App::areas`) and texts (indices into the notes).
    areas: Vec<usize>,
    texts: Vec<usize>,
    /// The area that covers the window under it, if it is modal.
    backdrop: Option<Action>,
}

impl App {
    /// The tree of what was painted last.
    pub fn access_tree(&mut self) -> TreeUpdate {
        let notes = NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()));
        let mut b = Builder::new();
        let (aw, ah, e) = notes.size;
        let mut root = Node::new(Role::Window);
        root.set_label(self.title());
        root.set_transform(Affine::scale(e.max(0.1) as f64));
        let mut children = vec![];
        let mut focus = None;
        if let Some(p) = &self.prompt {
            let (id, f) = self.access_prompt(&mut b, p.text.clone(), p.detail.clone(), p.buttons.clone());
            children.push(id);
            focus = Some(f);
        } else {
            let layers = self.layers(&notes, aw, ah);
            for (i, l) in layers.iter().enumerate() {
                if i == 0 {
                    let (v, f) = self.access_base(&mut b, &notes, l, ah);
                    children.extend(v);
                    focus = f;
                } else {
                    let (id, f) = self.access_layer(&mut b, &notes, l, i);
                    children.push(id);
                    // The layer on top has the keyboard.
                    focus = Some(f);
                }
            }
        }
        if let Some(s) = self.tabs.get(self.current).and_then(|p| p.note.clone()) {
            let mut n = Node::new(Role::Status);
            n.set_label(crate::lang::sentence(&s));
            n.set_live(Live::Polite);
            children.push(b.add(LIVE, n));
        }
        root.set_children(children);
        b.add(ROOT, root);
        self.access.targets = b.targets;
        TreeUpdate { nodes: b.nodes, tree: Some(tree_info()), tree_id: TreeId::ROOT, focus: focus.unwrap_or(ROOT) }
    }

    /// Splits the areas into layers: each area covering the whole window starts a modal one.
    fn layers(&self, notes: &Notes, aw: f32, ah: f32) -> Vec<Layer> {
        let mut starts = vec![(0, None)];
        for (i, z) in self.areas.iter().enumerate() {
            if z.0[0] <= 0. && z.0[1] <= 0. && z.0[2] >= aw - 1. && z.0[3] >= ah - 1. {
                starts.push((i, Some(z.1)));
            }
        }
        let n = starts.len();
        let unsaid = self.mini_bar_areas();
        (0..n)
            .map(|k| {
                let (a, backdrop) = starts[k];
                let z = if k + 1 < n { starts[k + 1].0 } else { self.areas.len() };
                // A text drawn just before the backdrop belongs below it.
                let texts = (0..notes.texts.len()).filter(|&t| (k == 0 || notes.texts[t].seq > a) && (k + 1 == n || notes.texts[t].seq <= z)).collect();
                // What covers the window under it is not a control.
                Layer { areas: (a + backdrop.is_some() as usize..z).filter(|i| !unsaid.contains(i)).collect(), texts, backdrop }
            })
            .collect()
    }

    /// The window itself: tabs, bars, panels and the document.
    fn access_base(&mut self, b: &mut Builder, notes: &Notes, l: &Layer, ah: f32) -> (Vec<NodeId>, Option<NodeId>) {
        let top = TAB_HEIGHT + BAR_HEIGHT;
        let format_end = top + self.format_height();
        let formula_end = format_end + self.formula_height();
        let footer = if self.tabs.is_empty() { ah + 1. } else { ah - FOOTER_HEIGHT };
        // Which group each area and text goes to, by where it is.
        let group = |r: Rect| {
            let y = r[1] + r[3] / 2.;
            if y < TAB_HEIGHT {
                0
            } else if y < top {
                1
            } else if y < format_end {
                2
            } else if y < formula_end {
                3
            } else if y >= footer {
                5
            } else {
                4
            }
        };
        let mut items: [Vec<(Rect, NodeId)>; 6] = Default::default();
        let mut used_texts = HashSet::new();
        let mut focus = None;
        let pane = self.access.pane;
        let mut seen: Vec<Action> = vec![];
        for &i in &l.areas {
            let (r, a) = self.areas[i];
            if ignored(a) || seen.contains(&a) {
                continue;
            }
            seen.push(a);
            let Some(id) = self.access_area(b, notes, (&l.texts, &l.texts), &mut used_texts, r, a) else { continue };
            if pane.is_some_and(|p| p.1 == a) || self.side_has(a) || self.trouble_has(a) {
                focus = Some(id);
            }
            self.access_side(b, notes, &l.texts, r, a);
            if let Action::TextField(f) = a {
                if self.focus == Some(f) || self.is_editing() && matches!(f, FieldId::Cell | FieldId::Formula) && self.drawn_fields.iter().any(|d| d.0 == f) {
                    focus = focus.or(Some(id));
                }
            }
            items[group(r)].push((r, id));
        }
        for &t in &l.texts {
            if used_texts.contains(&t) {
                continue;
            }
            let d = &notes.texts[t];
            let mut n = Node::new(Role::Label);
            n.set_value(plain(&d.s));
            n.set_bounds(bounds(d.rect));
            let id = b.id(("label", &d.s, d.rect[0] as i32, d.rect[1] as i32));
            items[group(d.rect)].push((d.rect, b.add(id, n)));
        }
        self.tell_apart(b, &items[4]);
        for v in items.iter_mut() {
            v.light_sort_by(|p, q| ((p.0[1] / 8.) as i32, p.0[0]).partial_cmp(&((q.0[1] / 8.) as i32, q.0[0])).unwrap_or(std::cmp::Ordering::Equal));
        }
        let mut out = vec![];
        let names = ["Documentos", "Barra principal", if matches!(self.view(), Some(View::Slides(_))) { "Barra de diapositivas" } else { "Barra de formato" }, "Barra de fórmulas", "", "Barra de estado"];
        let roles = [Role::TabList, Role::Toolbar, Role::Toolbar, Role::Toolbar, Role::Unknown, Role::Status];
        let ids = [TABS, TOP, FORMAT, FORMULA, NodeId(0), FOOTER];
        for k in [0, 1, 2, 3] {
            if !items[k].is_empty() {
                let mut n = Node::new(roles[k]);
                n.set_label(crate::lang::tr(names[k]));
                n.set_children(items[k].iter().map(|x| x.1).collect::<Vec<_>>());
                out.push(b.add(ids[k], n));
            }
        }
        // The panels and whatever else is over the document, then the document.
        out.extend(items[4].iter().map(|x| x.1));
        if let Some((id, f)) = self.access_document(b) {
            out.push(id);
            focus = focus.or(f);
        }
        if !items[5].is_empty() {
            let mut n = Node::new(Role::Status);
            n.set_label(crate::lang::tr(names[5]));
            n.set_children(items[5].iter().map(|x| x.1).collect::<Vec<_>>());
            out.push(b.add(FOOTER, n));
        }
        (out, focus)
    }

    /// A dialog, panel or menu over the window.
    fn access_layer(&mut self, b: &mut Builder, notes: &Notes, l: &Layer, k: usize) -> (NodeId, NodeId) {
        if l.backdrop == Some(Action::CloseMenu) {
            if let Some(r) = self.access_menu(b, notes, l) {
                return r;
            }
        }
        let shown = self.dialog.as_ref().or_else(|| self.shown_form());
        let generic = l.backdrop == Some(Action::Dialog(dialog::Act::Nothing)) && shown.is_some();
        let (controls, focus_id) = shown.filter(|_| generic).map(|d| d.access_controls()).unwrap_or_default();
        let mut used_texts = HashSet::new();
        let mut items: Vec<(Rect, NodeId)> = vec![];
        let mut focus = None;
        let mut seen: Vec<Action> = vec![];
        // The title: the first big text.
        let title = l.texts.iter().find(|&&t| notes.texts[t].size >= 15.5).or(l.texts.first()).copied();
        if let Some(t) = title {
            used_texts.insert(t);
        }
        let mut lists: HashMap<u8, Vec<NodeId>> = HashMap::new();
        // The row that goes with what is typed, which keeps the keyboard.
        let follows = self.dialog.as_ref().filter(|_| generic).and_then(|d| d.access_follows());
        let mut chosen = None;
        // An option of a list or what another control has now is not the name of the one beside it.
        let within: Vec<Rect> = l.areas.iter().filter(|&&i| matches!(self.areas[i].1, Action::TextField(_) | Action::Data(DataAction::Focus(0..=0xFE)) | Action::Dialog(dialog::Act::Choose(..) | dialog::Act::DropDown(_) | dialog::Act::Button(_)))).map(|&i| self.areas[i].0).collect();
        let names: Vec<usize> = l.texts.iter().copied().filter(|&t| {
            let (x, y) = centre(notes.texts[t].rect);
            !within.iter().any(|r| crate::inside(*r, x, y))
        }).collect();
        for &i in &l.areas {
            let (r, a) = self.areas[i];
            if ignored(a) || seen.contains(&a) {
                continue;
            }
            seen.push(a);
            // The controls of a keyboard dialog know their kind, state and focus.
            let info = |id: u8| controls.iter().find(|c| c.id == id);
            let Some(id) = self.access_area(b, notes, (&l.texts, &names), &mut used_texts, r, a) else { continue };
            if matches!(a, Action::Picker(picker::Op::Row(i)) if self.picker.open.as_ref().is_some_and(|p| p.chosen_row() == Some(i as usize))) {
                chosen = Some(id);
            }
            let mine = match a {
                Action::TextField(FieldId::Dialog(c)) | Action::Dialog(dialog::Act::Toggle(c) | dialog::Act::DropDown(c) | dialog::Act::Palette(c) | dialog::Act::Button(c) | dialog::Act::Cuts(c, _)) => Some(c),
                Action::Dialog(dialog::Act::Choose(c, _)) => Some(c),
                Action::Dialog(dialog::Act::Accept) => Some(dialog::ACCEPT),
                Action::Dialog(dialog::Act::Cancel) => Some(dialog::CANCEL),
                Action::PrintDialog(print::Press::Choice(i, u8::MAX)) => {
                    // Unless what is typed goes to a field in it.
                    if self.print_row(i).is_some_and(|p| p.1) && !notes.fields.iter().any(|x| crate::inside(r, x.0[0] + 1., x.0[1] + 1.)) {
                        focus = Some(id);
                    }
                    None
                }
                _ if self.ring_has(a) => {
                    focus = Some(id);
                    None
                }
                _ => None,
            };
            if let Some(c) = mine.and_then(info) {
                let n = &mut b.nodes.last_mut().expect("just added").1;
                match (c.kind, a) {
                    (dialog::Ctl::Check, _) => {
                        n.set_role(Role::CheckBox);
                        n.set_toggled(Toggled::from(c.value != 0));
                    }
                    (dialog::Ctl::Combo | dialog::Ctl::Color, _) => {
                        n.set_role(if c.kind == dialog::Ctl::Combo { Role::ComboBox } else { Role::Button });
                        n.set_has_popup(if c.kind == dialog::Ctl::Combo { HasPopup::Listbox } else { HasPopup::Dialog });
                        if let Some(t) = label_for(notes, &names, r) {
                            let current = n.label().unwrap_or_default().to_string();
                            n.set_label(if current.is_empty() || current == plain(&notes.texts[t].s) { plain(&notes.texts[t].s) } else { format!("{}: {current}", plain(&notes.texts[t].s)) });
                        }
                    }
                    (dialog::Ctl::List, Action::Dialog(dialog::Act::Choose(_, o))) => {
                        n.set_role(Role::ListBoxOption);
                        n.set_selected(o as usize == c.value);
                        n.set_position_in_set(o as usize + 1);
                        n.set_size_of_set(c.options);
                    }
                    (dialog::Ctl::Tabs, Action::Dialog(dialog::Act::Choose(_, o))) => {
                        n.set_role(Role::Tab);
                        n.set_selected(o as usize == c.value);
                        n.set_position_in_set(o as usize + 1);
                        n.set_size_of_set(c.options);
                    }
                    _ => {}
                }
                if matches!(c.kind, dialog::Ctl::List | dialog::Ctl::Tabs) {
                    lists.entry(c.id).or_default().push(id);
                    let on = matches!(a, Action::Dialog(dialog::Act::Choose(_, o)) if o as usize == c.value);
                    if c.id == focus_id && on {
                        focus = Some(id);
                    }
                    if follows == Some(c.id) && on {
                        chosen = Some(id);
                    }
                    continue;
                }
                if c.id == focus_id {
                    focus = Some(id);
                }
            } else if let Action::TextField(f) = a {
                if self.focus == Some(f) || notes.fields.iter().any(|x| crate::inside(r, x.0[0] + 1., x.0[1] + 1.)) {
                    focus = focus.or(Some(id));
                }
            }
            items.push((r, id));
        }
        if let (Some(f), Some(c)) = (focus, chosen) {
            if let Some((_, n)) = b.nodes.iter_mut().find(|n| n.0 == f && n.0 != c) {
                n.set_active_descendant(c);
            }
        }
        self.tell_apart(b, &items);
        // Lists and tab rows of a keyboard dialog, each as one control with its options.
        for (c, v) in lists {
            let kind = controls.iter().find(|x| x.id == c).map(|x| x.kind);
            let mut n = Node::new(if kind == Some(dialog::Ctl::Tabs) { Role::TabList } else { Role::ListBox });
            let rects: Vec<Rect> = v.iter().filter_map(|id| b.targets.get(id)).map(|t| match t {
                Target::Area(r) | Target::Field(_, r) | Target::Doc(r) => *r,
            }).collect();
            let r = rects.iter().fold(rects.first().copied().unwrap_or_default(), |a, r| union(a, *r));
            n.set_bounds(bounds(r));
            n.set_children(v);
            if n.role() == Role::ListBox {
                let own = self.dialog.as_ref().map_or("", |d| d.access_list(c));
                let name = if own.is_empty() { label_for(notes, &names, r).map(|t| plain(&notes.texts[t].s)) } else { Some(crate::lang::tr(own).to_string()) };
                // One with nothing beside it is what the dialog is for.
                let of = || self.dialog.as_ref().or_else(|| self.shown_form()).map(|d| crate::lang::tr(&d.access_title()).to_string());
                if let Some(s) = name.filter(|s| !s.is_empty()).or_else(of) {
                    n.set_label(s);
                }
            }
            let id = b.id(("list", k, c));
            items.push((r, b.add(id, n)));
        }
        for &t in &l.texts {
            if used_texts.contains(&t) {
                continue;
            }
            let d = &notes.texts[t];
            let mut n = Node::new(Role::Label);
            n.set_value(plain(&d.s));
            n.set_bounds(bounds(d.rect));
            let id = b.id(("label", k, &d.s, d.rect[0] as i32, d.rect[1] as i32));
            items.push((d.rect, b.add(id, n)));
        }
        items.light_sort_by(|p, q| ((p.0[1] / 8.) as i32, p.0[0]).partial_cmp(&((q.0[1] / 8.) as i32, q.0[0])).unwrap_or(std::cmp::Ordering::Equal));
        let mut n = Node::new(Role::Dialog);
        n.set_modal();
        let name = if generic { self.dialog.as_ref().or_else(|| self.shown_form()).map(|d| crate::lang::tr(&d.access_title()).to_string()) } else { None };
        if let Some(s) = name.or_else(|| title.map(|t| plain(&notes.texts[t].s))) {
            n.set_label(s);
        }
        n.set_children(items.iter().map(|x| x.1).collect::<Vec<_>>());
        let id = b.id(("layer", k, format!("{:?}", l.backdrop)));
        b.add(id, n);
        (id, focus.unwrap_or(id))
    }

    /// The open menu, with its entries, check marks, shortcuts and the keyboard's entry.
    fn access_menu(&mut self, b: &mut Builder, notes: &Notes, l: &Layer) -> Option<(NodeId, NodeId)> {
        let m = self.menu.as_ref()?;
        let bar::List::Options(v) = &m.what else { return None };
        let which = m.which;
        let mut children = vec![];
        let mut focus = None;
        let mut taken = vec![false; l.areas.len()];
        // Not those of the menus it was opened from, which are still in view.
        let own = self.menu_levels.last().map_or(0, |l| l.0);
        for (i, c) in v.iter().enumerate() {
            let Some(a) = c.order else { continue };
            let text = if bar::is_document_cmd(c.order) { c.text.clone() } else { crate::lang::tr(&c.text).to_string() };
            let checked = text.trim_start().starts_with('✓');
            let checkable = checked || text.starts_with("     ");
            let mut n = Node::new(if checkable { Role::MenuItemCheckBox } else { Role::MenuItem });
            // The tick can also be what it puts, as the sign of a list.
            n.set_label(Some(plain(&text)).filter(|s| !s.is_empty()).unwrap_or_else(|| text.trim_start_matches("✓ ").trim().to_string()));
            if checkable {
                n.set_toggled(Toggled::from(checked));
            }
            let keys = self.shown_keys(c.order, c.shortcut);
            if !keys.is_empty() {
                n.set_keyboard_shortcut(crate::lang::shortcut(keys));
            }
            let id = b.id(("menu item", i, &c.text));
            if c.off {
                n.set_disabled();
                children.push(b.add(id, n));
                continue;
            }
            if opens_menu(a) {
                n.set_has_popup(HasPopup::Menu);
            }
            n.add_action(Ax::Click);
            // Its area: the first one not taken with its command.
            if let Some(k) = l.areas.iter().enumerate().position(|(k, &z)| !taken[k] && z >= own && self.areas[z].1 == a) {
                taken[k] = true;
                let r = self.areas[l.areas[k]].0;
                n.set_bounds(bounds(r));
                b.target(id, Target::Area(r));
            }
            if which == Some(i) {
                focus = Some(id);
            }
            children.push(b.add(id, n));
        }
        let _ = notes;
        let mut n = Node::new(Role::Menu);
        if let Some(s) = self.menu_name(m) {
            n.set_label(s);
        }
        n.set_children(children);
        b.add(MENU, n);
        Some((MENU, focus.unwrap_or(MENU)))
    }

    /// A question (save before closing?…) with its buttons; the first one is the default.
    fn access_prompt(&mut self, b: &mut Builder, text: String, detail: String, buttons: Vec<(&'static str, Action)>) -> (NodeId, NodeId) {
        let mut children = vec![];
        let mut focus = PROMPT;
        let at = self.prompt_button().unwrap_or(0);
        let mut t = Node::new(Role::Label);
        t.set_value(crate::lang::tr(&text));
        children.push(b.add(NodeId(12), t));
        if !detail.is_empty() {
            let mut t = Node::new(Role::Label);
            t.set_value(crate::lang::tr(&detail));
            children.push(b.add(NodeId(13), t));
        }
        for (i, (s, a)) in buttons.iter().enumerate() {
            let mut n = Node::new(if i == 0 { Role::DefaultButton } else { Role::Button });
            n.set_label(crate::lang::tr(s));
            n.add_action(Ax::Click);
            let id = b.id(("prompt", i, s));
            if let Some(r) = self.areas.iter().find(|z| z.1 == *a).map(|z| z.0) {
                n.set_bounds(bounds(r));
                b.target(id, Target::Area(r));
            }
            if i == at {
                focus = id;
            }
            children.push(b.add(id, n));
        }
        let mut n = Node::new(Role::AlertDialog);
        n.set_modal();
        n.set_label(crate::lang::tr(&text));
        if !detail.is_empty() {
            n.set_description(crate::lang::tr(&detail));
        }
        n.set_children(children);
        (b.add(PROMPT, n), focus)
    }

    /// The node of one area: a button, tab, check box or field, named by the text drawn in it.
    fn access_area(&mut self, b: &mut Builder, notes: &Notes, (texts, names): (&[usize], &[usize]), used: &mut HashSet<usize>, r: Rect, a: Action) -> Option<NodeId> {
        if let Action::TextField(f) = a {
            return Some(self.access_field(b, notes, (texts, names), used, r, f));
        }
        let inner: Vec<usize> = texts.iter().copied().filter(|&t| {
            let (x, y) = centre(notes.texts[t].rect);
            crate::inside(r, x, y)
        }).collect();
        let text = plain(&inner.iter().map(|&t| notes.texts[t].s.as_str()).collect::<Vec<_>>().join(" "));
        // A field of a panel that does not have the keyboard is a field too, with what it has, and a cell
        // of a table to fill in, also with nothing.
        let cell = matches!(a, Action::Dialog(dialog::Act::Grid(..)));
        if cell || matches!(a, Action::Data(DataAction::Focus(_))) {
            let mut n = Node::new(if cell { Role::Cell } else { Role::TextInput });
            n.set_label(notes.called(r).or_else(|| before(notes, names, r)).unwrap_or_else(|| crate::lang::tr("Campo de texto").into()));
            n.set_value(text);
            n.set_bounds(bounds(r));
            n.add_action(Ax::Click);
            used.extend(inner);
            let id = b.id(("area", format!("{a:?}")));
            b.target(id, Target::Area(r));
            return Some(b.add(id, n));
        }
        let cells = a == Action::StylesMenu && matches!(self.view(), Some(View::Sheet(_)));
        let marks = matches!(a, Action::MenuColor(true) | Action::LastColor(true)) && matches!(self.view(), Some(View::Word(_)));
        let tip = plain(crate::lang::tr(if cells { "Estilo de la celda" } else if marks { "Color de resaltado del texto" } else { tooltip(a) }));
        // The tooltip says what it is; a text that is not a symbol says what it holds (the
        // font, the size, the cell in the Name Box).
        let name = match (tip.is_empty(), text.is_empty() || symbolic(&text) || text == tip) {
            (true, _) => text,
            (false, true) => tip,
            (false, false) => format!("{tip}: {text}"),
        };
        let name = match a {
            Action::Color(_, Some(k)) | Action::Dialog(dialog::Act::Color(_, Some(k))) | Action::WriterLayout(writer_layout::Am::Shade(Some(k)) | writer_layout::Am::Color(_, Some(k)) | writer_layout::Am::PageColor(Some(k)) | writer_layout::Am::More(writer_layout::more_tools::More::Shade(Some(k)))) | Action::Impress(impress::Op::Outline(Some(k))) => picker::theme_name(k).unwrap_or_else(|| picker::color_text(k)),
            Action::Table(f, c) => format!("{f} × {c}"),
            // Each document has its cross.
            Action::Close(i) => self.tabs.get(i).map_or(name.clone(), |t| format!("{name}: {}", t.title)),
            _ => name,
        };
        let name = match self.ribbon_name(a, r) {
            Some(s) if name.is_empty() || symbolic(&name) => plain(s),
            _ => name,
        };
        let name = match a {
            Action::Ribbon(ribbon::Op::Part(ribbon::parts::Part::TableStyle(i))) => self.table_style_name(i),
            Action::Ribbon(ribbon::Op::Part(ribbon::parts::Part::Slides(impress::at_hand::AtHand::Look(k)))) => ribbon::quick_looks::name(k),
            Action::Style(i) if name.is_empty() => self.ribbon_style(i as usize),
            Action::Ribbon(ribbon::Op::Style(i)) if name.is_empty() => self.ribbon_style(i as usize),
            _ => name,
        };
        // A colour whose label is not beside it, or says less than what it is.
        let name = match (a, &self.dialog) {
            (Action::Dialog(dialog::Act::Palette(i)), Some(d)) if !d.access_list(i).is_empty() => crate::lang::tr(d.access_list(i)).to_string(),
            _ => name,
        };
        let name = if name.is_empty() { shown_only(a, r, notes, names) } else { name };
        let says = || notes.says.iter().filter(|x| x.0 == r).map(|x| &x.1);
        let name = notes.called(r).unwrap_or(name);
        // A row of printing: what it is and what it has now.
        let print = if let Action::PrintDialog(print::Press::Choice(i, u8::MAX)) = a { self.print_row(i) } else { None };
        let name = print.map_or(name, |p| p.0);
        // The arrows of a row, beside those of the sheets in the preview.
        let name = match a {
            Action::PrintDialog(print::Press::Step(i, _)) => match self.print_row(i) {
                Some((row, _)) => format!("{}: {name}", row.split(": ").next().unwrap_or(&row)),
                None => name,
            },
            _ => name,
        };
        let combo = says().any(|s| matches!(s, Says::Combo));
        let name = match before(notes, names, r).filter(|_| combo) {
            Some(of) if name.is_empty() || name == of => of,
            Some(of) => format!("{of}: {name}"),
            None => name,
        };
        if name.is_empty() {
            return None;
        }
        used.extend(inner.iter().copied());
        let check = notes.checks.iter().find(|c| {
            let (x, y) = centre(c.0);
            crate::inside(r, x, y)
        });
        let on = says().find_map(|s| if let Says::Row(on) | Says::Tab(on) = s { Some(*on) } else { None });
        let role = match a {
            Action::Tab(_) | Action::Sheet(_) => Role::Tab,
            _ if says().any(|s| matches!(s, Says::Tab(_))) => Role::Tab,
            _ if combo => Role::ComboBox,
            Action::PrintDialog(print::Press::Choice(_, u8::MAX)) => return Some(self.access_group(b, name, r, a)),
            _ if on.is_some() && check.is_none() => Role::ListBoxOption,
            _ if check.is_some_and(|c| c.2) => Role::RadioButton,
            _ if check.is_some() => Role::CheckBox,
            _ => Role::Button,
        };
        let mut n = Node::new(role);
        n.set_label(name);
        n.set_bounds(bounds(r));
        n.add_action(Ax::Click);
        if let Some(on) = on {
            n.set_selected(on);
        }
        if combo {
            n.set_has_popup(HasPopup::Listbox);
        }
        match a {
            Action::Tab(i) => n.set_selected(i == self.current),
            Action::Sheet(i) => n.set_selected(matches!(self.view(), Some(View::Sheet(v)) if v.idx == i || v.in_group(i))),
            _ => {}
        }
        if let Some(c) = check {
            n.set_toggled(Toggled::from(c.1));
        } else if notes.pressed.iter().any(|p| p.0 == r && p.1) {
            n.set_toggled(Toggled::True);
        } else if toggles(a) {
            n.set_toggled(Toggled::False);
        }
        if opens_menu(a) {
            n.set_has_popup(HasPopup::Menu);
        }
        // The arrow of a field with a list.
        if matches!(a, Action::Dialog(dialog::Act::Combo(..)) | Action::Side(SideAct::In(_, dialog::Act::Combo(..)))) {
            n.set_has_popup(HasPopup::Listbox);
        }
        let id = b.id(("area", format!("{a:?}")));
        b.target(id, Target::Area(r));
        Some(b.add(id, n))
    }

    /// The fields and lists of a dialog that are in a table have the name of their row or of their column, and the buttons of the
    /// placeholders of a slide are the same in each: those with the same name say which one of them they are. An option of printing, of what.
    fn tell_apart(&self, b: &mut Builder, items: &[(Rect, NodeId)]) {
        let mut same: Vec<(String, Vec<(Rect, NodeId)>)> = vec![];
        for (r, id) in items {
            let Some(n) = b.nodes.iter().find(|n| n.0 == *id).map(|n| &n.1) else { continue };
            let holder = || self.areas.iter().any(|z| z.0 == *r && matches!(z.1, Action::Impress(impress::Op::Extra(impress::OpX::Holder(..)))));
            if !(matches!(n.role(), Role::TextInput | Role::ComboBox | Role::RadioButton) || holder()) {
                continue;
            }
            let name = n.label().unwrap_or_default();
            match same.iter_mut().find(|s| s.0 == name) {
                Some(s) => s.1.push((*r, *id)),
                None => same.push((name.to_string(), vec![(*r, *id)])),
            }
        }
        for (name, v) in same.iter().filter(|s| s.1.len() > 1) {
            for (k, (r, id)) in v.iter().enumerate() {
                let of = self.areas.iter().find(|z| z.0 == *r).and_then(|z| if let Action::PrintDialog(print::Press::Choice(i, 0..=0xFE)) = z.1 { self.print_row(i) } else { None });
                let which = match of {
                    Some((row, _)) => format!("{}: {name}", row.split(": ").next().unwrap_or(&row)),
                    None => format!("{name} ({})", trf!("{} de {}", k + 1, v.len())),
                };
                if let Some(n) = b.nodes.iter_mut().find(|n| n.0 == *id) {
                    n.1.set_label(which);
                }
            }
        }
    }
    /// A row with controls of its own.
    fn access_group(&self, b: &mut Builder, name: String, r: Rect, a: Action) -> NodeId {
        let mut n = Node::new(Role::Group);
        n.set_label(name);
        n.set_bounds(bounds(r));
        n.add_action(Ax::Click);
        let id = b.id(("area", format!("{a:?}")));
        b.target(id, Target::Area(r));
        b.add(id, n)
    }
    /// A control of the panel of properties says what it is, as in its dialog.
    fn access_side(&self, b: &mut Builder, notes: &Notes, texts: &[usize], r: Rect, a: Action) {
        let c = self.side_control(a);
        let Some((_, n)) = b.nodes.last_mut() else { return };
        if let Action::Side(SideAct::Fold(s)) = a {
            n.set_expanded(self.side_is_open(s));
        }
        if let Action::Side(SideAct::More(s)) = a {
            n.set_label(format!("{}: {}", crate::lang::tr(s.title()), crate::lang::tr("Más…")));
        }
        let Some(c) = c.filter(|_| matches!(a, Action::Side(_))) else { return };
        match c.kind {
            dialog::Ctl::Check => {
                n.set_role(Role::CheckBox);
                n.set_toggled(Toggled::from(c.value != 0));
            }
            dialog::Ctl::Combo | dialog::Ctl::Color => {
                n.set_role(if c.kind == dialog::Ctl::Combo { Role::ComboBox } else { Role::Button });
                n.set_has_popup(if c.kind == dialog::Ctl::Combo { HasPopup::Listbox } else { HasPopup::Dialog });
                if let Some(t) = label_for(notes, texts, r) {
                    let (name, now) = (plain(&notes.texts[t].s), n.label().unwrap_or_default().to_string());
                    let name = match a {
                        // The filling and the line have one each.
                        Action::Side(SideAct::In(s, _)) if c.kind == dialog::Ctl::Color => format!("{}: {name}", crate::lang::tr(s.title())),
                        _ if now.is_empty() || now == name => name,
                        _ => format!("{name}: {now}"),
                    };
                    n.set_label(name);
                }
            }
            _ => {}
        }
    }
    /// A text field: its value, cursor and selection, and the label next to it as its name.
    fn access_field(&mut self, b: &mut Builder, notes: &Notes, (texts, names): (&[usize], &[usize]), used: &mut HashSet<usize>, r: Rect, f: FieldId) -> NodeId {
        let shown: Vec<&str> = notes
            .fields
            .iter()
            .filter(|x| crate::inside(r, x.0[0] + 1., x.0[1] + 1.))
            .map(|x| x.1.as_str())
            .chain(texts.iter().filter(|&&t| {
                let (x, y) = centre(notes.texts[t].rect);
                crate::inside(r, x, y)
            }).map(|&t| notes.texts[t].s.as_str()))
            .collect();
        for &t in texts {
            let (x, y) = centre(notes.texts[t].rect);
            if crate::inside(r, x, y) {
                used.insert(t);
            }
        }
        let password = matches!(f, FieldId::Print(super::print::KEYS..)) || matches!(f, FieldId::Dialog(i) if self.dialog.as_ref().is_some_and(|d| d.access_controls().0.iter().any(|c| c.id == i && c.kind == dialog::Ctl::Password)))
            || shown.iter().any(|s| !s.is_empty() && s.chars().all(|c| c == '•'));
        let field = self.field(f).cloned().unwrap_or_default();
        let (value, cur, anchor) = if password {
            let n = |i: usize| field.text.get(..i).map_or(0, |s| s.chars().count()) * '•'.len_utf8();
            ("•".repeat(field.text.chars().count()), n(field.cur), n(field.anchor))
        } else {
            (field.text.clone(), field.cur, field.anchor)
        };
        // Its name: fixed for the window's own fields; in dialogs, the text left of it on the
        // same row, or just above it.
        let fixed = match f {
            FieldId::Search | FieldId::Filter => "Buscar",
            FieldId::ReplaceField => "Reemplazar por",
            FieldId::Formula => "Barra de fórmulas",
            FieldId::Cell => "Celda",
            FieldId::Rect => "Cuadro de nombre",
            FieldId::SheetName => "Nombre de la hoja",
            FieldId::Notes => "Notas",
            FieldId::Equation => "Ecuación",
            FieldId::Picker => self.picker.open.as_ref().map_or("", |p| p.field_name()),
            FieldId::Dialog(i) => self.dialog.as_ref().map_or("", |d| d.access_list(i)),
            _ => "",
        };
        // After another control, what names both is further to the left; a field alone may say in grey what it is for.
        let grey = || Some(plain(shown.iter().find(|s| !s.is_empty())?)).filter(|_| value.is_empty() && !password);
        let near = || notes.called(r).or_else(|| before(notes, names, r)).or_else(grey);
        let name = if fixed.is_empty() { near().unwrap_or_else(|| crate::lang::tr("Campo de texto").to_string()) } else { crate::lang::tr(fixed).to_string() };
        let role = if password {
            Role::PasswordInput
        } else if f == FieldId::Search {
            Role::SearchInput
        } else if value.contains('\n') || f == FieldId::Notes {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        };
        let id = b.id(("field", format!("{f:?}")));
        let mut n = Node::new(role);
        n.set_label(name);
        n.set_bounds(bounds(r));
        n.add_action(Ax::Focus);
        n.add_action(Ax::Click);
        if !password {
            n.add_action(Ax::SetValue);
        }
        n.add_action(Ax::SetTextSelection);
        let lines: Vec<text::Line> = value.split('\n').map(|s| text::Line { text: s.to_string(), rect: r, newline: true }).collect();
        let k = lines.len();
        let mut lines = lines;
        if let Some(l) = lines.last_mut() {
            l.newline = false;
        }
        let place = |i: usize| {
            let i = i.min(value.len());
            let l = value[..i].matches('\n').count().min(k - 1);
            let begin = value[..i].rfind('\n').map_or(0, |p| p + 1);
            (l, i - begin)
        };
        let runs = text::runs(b, id, &lines);
        text::select(&mut n, &runs, &lines, Some((place(anchor), place(cur))));
        n.set_children(runs);
        b.target(id, Target::Field(f, r));
        b.add(id, n)
    }

    /// A screen reader pressed, focused, typed into or asked for the menu of a node.
    pub fn access_action(&mut self, r: ActionRequest) -> Option<WindowCommand> {
        let t = self.access.targets.get(&r.target_node).copied()?;
        match (r.action, t) {
            (Ax::ShowContextMenu, Target::Area(c) | Target::Field(_, c) | Target::Doc(c)) => {
                let (x, y) = centre(c);
                self.right_click(x, y);
                None
            }
            (Ax::SetValue, Target::Field(f, _)) => {
                if let Some(ActionData::Value(v)) = r.data {
                    let c = self.field(f)?;
                    *c = crate::text_field::TextField::new(&v);
                    if f == FieldId::Search {
                        self.find_again();
                    }
                }
                None
            }
            (Ax::SetTextSelection, Target::Field(f, _)) => {
                let Some(ActionData::SetTextSelection(s)) = r.data else { return None };
                let c = self.field(f)?;
                // Character `i` of line `l` (the run with that id) to a byte of the field.
                let lines: Vec<&str> = c.text.split('\n').collect();
                let byte = |p: accesskit::TextPosition| {
                    let l = (0..lines.len()).find(|l| text::run_id(r.target_node, *l) == p.node)?;
                    let begin: usize = lines[..l].iter().map(|s| s.len() + 1).sum();
                    Some(begin + lines[l].char_indices().nth(p.character_index).map_or(lines[l].len(), |x| x.0))
                };
                let (a, z) = (byte(s.anchor)?, byte(s.focus)?);
                c.anchor = a;
                c.cur = z;
                self.focus = Some(f);
                None
            }
            (Ax::Focus | Ax::Click, Target::Doc(_)) => {
                self.access.pane = None;
                None
            }
            (Ax::Focus | Ax::Click | Ax::Expand, Target::Area(c) | Target::Field(_, c)) => {
                let (x, y) = centre(c);
                self.access.pane = None;
                self.move_to(x, y);
                let a = self.press(x, y, Mods::default(), 1);
                let b = self.release(x, y);
                a.or(b)
            }
            _ => None,
        }
    }
}
fn union(a: Rect, b: Rect) -> Rect {
    let (x0, y0) = (a[0].min(b[0]), a[1].min(b[1]));
    [x0, y0, (a[0] + a[2]).max(b[0] + b[2]) - x0, (a[1] + a[3]).max(b[1] + b[3]) - y0]
}
