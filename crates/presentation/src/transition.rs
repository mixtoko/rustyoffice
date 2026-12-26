//! Transitions between slides: the common ones are read, chosen and written.
use ooxml::tree::{insert, Tree, Elem, Child};
use ooxml::xml::Node;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Nothing,
    Fade,
    Push,
    Wipe,
    Cover,
    /// The new slide opens from the middle (or closes in from the edges).
    Split,
    /// The old slide moves away, uncovering the new one (PowerPoint's `pull`).
    Uncover,
    /// Random blocks of the new slide appear.
    Dissolve,
    /// The new slide grows from the middle.
    Zoom,
    /// A growing circle shows the new slide.
    Shape,
    Diamond,
    Plus,
    Wedge,
    /// With this many spokes.
    Wheel(u8),
    /// Slats: up is horizontal ones, left vertical ones. The same for the next three.
    Blinds,
    Checker,
    Comb,
    Bars,
    /// Diagonal steps: left goes down to the left, right down to the right, up to the left and
    /// up, down to the right and up.
    Strips,
    /// The old slide fades to black and the new one from it.
    Black,
    /// The new slide comes spinning and growing.
    News,
    /// A different one each time.
    Random,
    /// What is on both slides goes to its new place (PowerPoint's `morph`).
    Morph(By),
}
/// What moves on its own in `Kind::Morph`: objects, or also each word or each letter of their texts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Object,
    Word,
    Letter,
}
impl By {
    /// Each one, how the file says it and its name.
    pub const ALL: [(By, &str, &str); 3] = [(By::Object, "byObject", "Objetos"), (By::Word, "byWord", "Palabras"), (By::Letter, "byChar", "Caracteres")];
    pub fn read(s: Option<&str>) -> By {
        By::ALL.iter().find(|b| Some(b.1) == s).map_or(By::Object, |b| b.0)
    }
    pub fn written(self) -> &'static str {
        By::ALL[self as usize].1
    }
}
/// Namespace of `Kind::Morph`.
const MORPH: &str = "http://schemas.microsoft.com/office/powerpoint/2015/09/main";
/// Which way what comes in moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Left,
    Right,
    Up,
    Down,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Transition {
    pub kind: Kind,
    pub dir: Direction,
    /// Duration in milliseconds.
    pub ms: u32,
}
pub const KINDS: [(Kind, &str); 23] = [
    (Kind::Nothing, "Sin transición"),
    (Kind::Morph(By::Object), "Transformación"),
    (Kind::Fade, "Desvanecer"),
    (Kind::Black, "Desvanecer a través del negro"),
    (Kind::Push, "Empujar"),
    (Kind::Wipe, "Barrido"),
    (Kind::Cover, "Cubrir"),
    (Kind::Uncover, "Descubrir"),
    (Kind::Split, "División"),
    (Kind::Dissolve, "Disolver"),
    (Kind::Zoom, "Zoom"),
    (Kind::Shape, "Círculo"),
    (Kind::Diamond, "Rombo"),
    (Kind::Plus, "Cruz"),
    (Kind::Wedge, "Cuña"),
    (Kind::Wheel(4), "Rueda"),
    (Kind::Blinds, "Persianas"),
    (Kind::Checker, "Damero"),
    (Kind::Comb, "Peine"),
    (Kind::Bars, "Barras aleatorias"),
    (Kind::Strips, "Escalera diagonal"),
    (Kind::News, "Noticias"),
    (Kind::Random, "Aleatoria"),
];
impl Kind {
    /// Position in `KINDS`.
    pub fn index(self) -> usize {
        KINDS.iter().position(|k| std::mem::discriminant(&k.0) == std::mem::discriminant(&self)).unwrap_or(0)
    }
    /// The ways it can go, with their names.
    pub fn directions(self) -> &'static [(Direction, &'static str)] {
        use Direction::*;
        match self {
            Kind::Push => &[(Left, "Hacia la izquierda"), (Right, "Hacia la derecha"), (Up, "Hacia arriba"), (Down, "Hacia abajo")],
            Kind::Wipe | Kind::Cover | Kind::Uncover => &[(Left, "Hacia la izquierda"), (Right, "Hacia la derecha"), (Up, "Hacia arriba"), (Down, "Hacia abajo")],
            Kind::Split => &[(Right, "Vertical hacia fuera"), (Left, "Vertical hacia dentro"), (Down, "Horizontal hacia fuera"), (Up, "Horizontal hacia dentro")],
            Kind::Zoom => &[(Left, "Hacia fuera"), (Right, "Hacia dentro")],
            Kind::Blinds | Kind::Checker | Kind::Comb | Kind::Bars => &[(Up, "Horizontal"), (Left, "Vertical")],
            Kind::Strips => &[(Left, "Hacia abajo a la izquierda"), (Right, "Hacia abajo a la derecha"), (Up, "Hacia arriba a la izquierda"), (Down, "Hacia arriba a la derecha")],
            _ => &[],
        }
    }
}

fn dir(s: Option<&str>) -> Direction {
    match s {
        Some("r") => Direction::Right,
        Some("u") => Direction::Up,
        Some("d") => Direction::Down,
        _ => Direction::Left,
    }
}

/// The transition element of a slide, inside or outside an alternate content.
fn of(sld: &Node) -> Option<&Node> {
    sld.child("transition").or_else(|| {
        sld.all_items("AlternateContent").find_map(|a| a.child("Choice").and_then(|c| c.child("transition")).or_else(|| a.child("Fallback").and_then(|c| c.child("transition"))))
    })
}
/// The transition of a slide.
pub fn read(sld: &Node) -> Transition {
    let Some(t) = of(sld) else { return Transition::default() };
    let ms = t.num::<u32>("dur").filter(|d| *d > 0).unwrap_or(match t.attr("spd") {
        Some("slow") => 1000,
        Some("med") => 750,
        _ => 500,
    });
    let Some(e) = t.children.iter().find(|h| !matches!(&*h.name, "sndAc" | "extLst")) else { return Transition { ms, ..Default::default() } };
    let kind = match &*e.name {
        "cut" => Kind::Nothing,
        "push" => Kind::Push,
        "wipe" => Kind::Wipe,
        "cover" => Kind::Cover,
        "pull" => Kind::Uncover,
        "split" => Kind::Split,
        "dissolve" => Kind::Dissolve,
        "zoom" => Kind::Zoom,
        "circle" => Kind::Shape,
        "diamond" => Kind::Diamond,
        "plus" => Kind::Plus,
        "wedge" => Kind::Wedge,
        "wheel" => Kind::Wheel(e.num::<u8>("spokes").unwrap_or(4).clamp(1, 32)),
        "blinds" => Kind::Blinds,
        "checker" => Kind::Checker,
        "comb" => Kind::Comb,
        "randomBar" => Kind::Bars,
        "strips" => Kind::Strips,
        "newsflash" => Kind::News,
        "random" => Kind::Random,
        "morph" => Kind::Morph(By::read(e.attr("option"))),
        "fade" if matches!(e.attr("thruBlk"), Some("1" | "true")) => Kind::Black,
        // The others are shown as the closest one we have.
        _ => Kind::Fade,
    };
    let d = match kind {
        // Split: left or right is vertical, up or down horizontal; left and up close in.
        Kind::Split => match (e.attr("orient") == Some("horz"), e.attr("dir") == Some("in")) {
            (false, true) => Direction::Left,
            (false, false) => Direction::Right,
            (true, true) => Direction::Up,
            (true, false) => Direction::Down,
        },
        Kind::Zoom if e.attr("dir") == Some("in") => Direction::Right,
        Kind::Blinds | Kind::Checker | Kind::Comb | Kind::Bars if e.attr("dir") != Some("vert") => Direction::Up,
        _ => match e.attr("dir") {
            // Diagonals.
            Some("lu") if kind == Kind::Strips => Direction::Up,
            Some("ru") if kind == Kind::Strips => Direction::Down,
            Some("rd" | "ru") => Direction::Right,
            d => dir(d),
        },
    };
    Transition { kind, dir: d, ms: ms.clamp(50, 60_000) }
}
/// Relationship id and name of the sound that plays when the slide comes in.
pub fn sound(sld: &Node) -> Option<(String, String)> {
    let s = of(sld)?.child("sndAc")?.child("stSnd")?.child("snd")?;
    Some((s.attr("embed")?.to_string(), s.attr("name").unwrap_or_default().to_string()))
}
/// Whether that sound starts again until another one comes.
pub fn sound_loops(sld: &Node) -> bool {
    of(sld).and_then(|t| t.child("sndAc")?.child("stSnd")?.attr("loop")).is_some_and(|v| matches!(v, "1" | "true"))
}
/// Whether the slide silences the one that was playing.
pub fn stops_sound(sld: &Node) -> bool {
    of(sld).and_then(|t| t.child("sndAc")?.child("endSnd")).is_some()
}
pub fn set_sound_loops(a: &mut Tree, on: bool) {
    with_all(a, &mut |_, e| {
        if let Some(s) = e.child_mut("sndAc").and_then(|s| s.child_mut("stSnd")) {
            if on { s.set_attr("loop", "1") } else { s.remove_attr("loop") }
        }
    });
}

/// Sets the transition in a slide's tree, replacing whatever was there.
pub fn set(a: &mut Tree, t: Transition) {
    // The automatic advance stays with the slide whatever its transition.
    let node = a.root.to_node();
    let old = read(&node);
    if old == t && of(&node).is_some() {
        return;
    }
    // The length of one that is not known here changes without losing it.
    if (old.kind, old.dir) == (t.kind, t.dir) && set_length(a, t.ms) {
        return;
    }
    // Sounds stay too, and so does not going on with a click.
    let (mut sound, mut clicks) = (None, None);
    a.root.walk(&mut |e| {
        if e.is("transition") && sound.is_none() {
            sound = e.child("sndAc").cloned();
            clicks = clicks.take().or(e.attr("advClick"));
        }
    });
    let advance = advance(&node);
    set_without_advance(a, t);
    if sound.is_some() || clicks.is_some() {
        with_all(a, &mut |_, e| {
            if let Some(c) = &clicks {
                e.set_attr("advClick", c);
            }
            if let Some(s) = &sound {
                e.children.push(Child::E(s.clone()));
            }
        });
    }
    set_advance(a, advance);
}
/// Changes only the length of a transition written with one of its own. False if it is not.
fn set_length(a: &mut Tree, ms: u32) -> bool {
    let mut any = false;
    a.root.walk_mut(&mut |e| {
        if e.is("transition") && e.attr("dur").is_some() {
            any = true;
            e.set_attr("p14:dur", &ms.to_string());
        }
    });
    any
}
/// Changes every copy of the slide's transition (an alternate content has two), adding one if
/// there is none.
fn with_all(a: &mut Tree, f: &mut dyn FnMut(usize, &mut Elem)) {
    let mut n = 0;
    a.root.walk_mut(&mut |e| {
        if e.is("transition") {
            f(n, e);
            n += 1;
        }
    });
    if n == 0 {
        let pre = a.root.prefix().to_string();
        let mut e = a.new(&if pre.is_empty() { "transition".to_string() } else { format!("{pre}:transition") });
        f(0, &mut e);
        insert(&mut a.root, e, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
    }
}
/// The sound that plays when the slide comes in: relationship id and name.
pub fn set_sound(a: &mut Tree, sound: Option<(&str, &str)>) {
    let pre = a.root.prefix().to_string();
    let p = if pre.is_empty() { String::new() } else { format!("{pre}:") };
    let new = sound.map(|(rel, name)| {
        let (rel, name) = (ooxml::tree::escape(rel), ooxml::tree::escape(name));
        a.from_text(&format!("<{p}sndAc><{p}stSnd><{p}snd xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:embed=\"{rel}\" name=\"{name}\"/></{p}stSnd></{p}sndAc>"))
    });
    if new.is_none() && sound_free(&a.root) {
        return;
    }
    with_all(a, &mut |_, e| {
        e.remove("sndAc");
        if let Some(s) = &new {
            let at = e.children.iter().position(|h| matches!(h, Child::E(x) if x.is("extLst"))).unwrap_or(e.children.len());
            e.children.insert(at, Child::E(s.clone()));
        }
    });
    a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("transition") && e.children.is_empty() && e.attr("advTm").is_none() && e.attr("advClick").is_none()));
}
fn sound_free(root: &Elem) -> bool {
    let mut any = false;
    root.walk(&mut |e| any |= e.is("sndAc"));
    !any
}
/// Seconds (in milliseconds) after which the slide goes on by itself in the show.
pub fn advance(sld: &Node) -> Option<u32> {
    let t = sld.child("transition").or_else(|| sld.all_items("AlternateContent").find_map(|a| a.child("Fallback").and_then(|c| c.child("transition")).or_else(|| a.child("Choice").and_then(|c| c.child("transition")))))?;
    t.num::<u32>("advTm").map(|m| m.min(24 * 3600 * 1000))
}
/// Whether a click goes on from this slide.
pub fn by_click(sld: &Node) -> bool {
    let t = sld.child("transition").or_else(|| sld.all_items("AlternateContent").find_map(|a| ["Choice", "Fallback"].iter().find_map(|k| a.child(k)?.child("transition"))));
    !t.is_some_and(|t| matches!(t.attr("advClick"), Some("0" | "false")))
}
pub fn set_by_click(a: &mut Tree, on: bool) {
    if by_click(&a.root.to_node()) == on {
        return;
    }
    with_all(a, &mut |_, e| if on { e.remove_attr("advClick") } else { e.set_attr("advClick", "0") });
    a.root.children.retain(|h| !matches!(h, Child::E(e) if says_nothing(e)));
}
/// A transition left with nothing at all.
fn says_nothing(e: &Elem) -> bool {
    e.is("transition") && e.children.is_empty() && ["spd", "advTm", "advClick"].iter().all(|k| e.attr(k).is_none())
}
/// Sets or removes the automatic advance, keeping the transition as it is.
pub fn set_advance(a: &mut Tree, ms: Option<u32>) {
    let pre = a.root.prefix().to_string();
    let mut any = false;
    a.root.walk_mut(&mut |e| {
        if e.is("transition") {
            any = true;
            match ms {
                Some(m) => e.set_attr("advTm", &m.to_string()),
                None => e.remove_attr("advTm"),
            }
        }
    });
    if let (false, Some(m)) = (any, ms) {
        let mut e = a.new(&if pre.is_empty() { "transition".to_string() } else { format!("{pre}:transition") });
        e.set_attr("advTm", &m.to_string());
        insert(&mut a.root, e, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
    }
    // A transition left with nothing at all goes.
    if ms.is_none() {
        a.root.children.retain(|h| !matches!(h, Child::E(e) if says_nothing(e)));
    }
}
/// Whether a child of the slide is its transition, on its own or as an alternative.
pub(crate) fn holds(e: &Elem) -> bool {
    e.is("transition") || e.is("AlternateContent") && e.elems().any(|c| c.elems().any(|x| x.is("transition")))
}
fn set_without_advance(a: &mut Tree, t: Transition) {
    let pre = a.root.prefix().to_string();
    let n = |l: &str| if pre.is_empty() { l.to_string() } else { format!("{pre}:{l}") };
    a.root.children.retain(|h| !matches!(h, Child::E(e) if holds(e)));
    if t.kind == Kind::Nothing {
        return;
    }
    let mut e = a.new(&n("transition"));
    e.set_attr("spd", if t.ms <= 500 { "fast" } else if t.ms <= 750 { "med" } else { "slow" });
    let side = match t.dir {
        Direction::Left => "l",
        Direction::Right => "r",
        Direction::Up => "u",
        Direction::Down => "d",
    };
    let (k, d) = match t.kind {
        Kind::Push => ("push", Some(side)),
        Kind::Wipe => ("wipe", Some(side)),
        Kind::Cover => ("cover", Some(side)),
        Kind::Uncover => ("pull", Some(side)),
        Kind::Split => ("split", None),
        Kind::Dissolve => ("dissolve", None),
        Kind::Zoom => ("zoom", (t.dir == Direction::Right).then_some("in")),
        Kind::Shape => ("circle", None),
        Kind::Diamond => ("diamond", None),
        Kind::Plus => ("plus", None),
        Kind::Wedge => ("wedge", None),
        Kind::Wheel(_) => ("wheel", None),
        Kind::Blinds | Kind::Checker | Kind::Comb | Kind::Bars => {
            let k = match t.kind {
                Kind::Blinds => "blinds",
                Kind::Checker => "checker",
                Kind::Comb => "comb",
                _ => "randomBar",
            };
            (k, Some(if matches!(t.dir, Direction::Up | Direction::Down) { "horz" } else { "vert" }))
        }
        Kind::Strips => ("strips", Some(match t.dir {
            Direction::Left => "ld",
            Direction::Right => "rd",
            Direction::Up => "lu",
            Direction::Down => "ru",
        })),
        Kind::News => ("newsflash", None),
        Kind::Random => ("random", None),
        // Who does not know it sees a fade.
        Kind::Fade | Kind::Black | Kind::Nothing | Kind::Morph(_) => ("fade", None),
    };
    let mut c = a.new(&n(k));
    if let Some(d) = d {
        c.set_attr("dir", d);
    }
    match t.kind {
        Kind::Split => {
            c.set_attr("orient", if matches!(t.dir, Direction::Up | Direction::Down) { "horz" } else { "vert" });
            c.set_attr("dir", if matches!(t.dir, Direction::Left | Direction::Up) { "in" } else { "out" });
        }
        Kind::Wheel(n) => c.set_attr("spokes", &n.to_string()),
        Kind::Black => c.set_attr("thruBlk", "1"),
        _ => {}
    }
    e.children.push(Child::E(c));
    if let Kind::Morph(by) = t.kind {
        let (mut old, mut new) = (String::new(), String::new());
        e.write(&mut old);
        e.children = vec![Child::E(a.from_text(&format!("<p159:morph xmlns:p159=\"{MORPH}\" option=\"{}\"/>", by.written())))];
        e.set_attr("p14:dur", &t.ms.to_string());
        e.write(&mut new);
        let e = a.from_text(&format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:p159=\"{MORPH}\" Requires=\"p159\">{}</mc:Choice><mc:Fallback>{old}</mc:Fallback></mc:AlternateContent>", new.replacen(" p14:dur=", " xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" p14:dur=", 1)));
        return put(a, e);
    }
    // A length of its own goes in PowerPoint's extension, with the nearest speed for the others.
    let e = if matches!(t.ms, 500 | 750 | 1000) {
        e
    } else {
        let mut old = String::new();
        e.write(&mut old);
        e.set_attr("p14:dur", &t.ms.to_string());
        let mut new = String::new();
        e.write(&mut new);
        a.from_text(&format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" Requires=\"p14\">{new}</mc:Choice><mc:Fallback>{old}</mc:Fallback></mc:AlternateContent>"))
    };
    put(a, e);
}
fn put(a: &mut Tree, e: Elem) {
    let at = a.root.children.iter().position(|h| matches!(h, Child::E(e) if e.is("timing") || e.is("extLst"))).unwrap_or(a.root.children.len());
    a.root.children.insert(at, Child::E(e));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The schema's default, which PowerPoint leaves out: to the left.
    #[test]
    fn push_without_direction() {
        let t = read(&Node::read(&b"<p:sld xmlns:p='p'><p:transition><p:push/></p:transition></p:sld>"[..]).unwrap());
        assert_eq!((t.kind, t.dir), (Kind::Push, Direction::Left));
    }
    #[test]
    fn reads_and_writes() {
        let x = "<p:sld xmlns:p='p' xmlns:mc='m'><p:cSld/><mc:AlternateContent><mc:Choice><p:transition spd='slow' p14:dur='1200'><p:push dir='r'/></p:transition></mc:Choice><mc:Fallback><p:transition><p:fade/></p:transition></mc:Fallback></mc:AlternateContent><p:timing/></p:sld>";
        let t = read(&Node::read(x.as_bytes()).unwrap());
        assert_eq!(t, Transition { kind: Kind::Push, dir: Direction::Right, ms: 1200 });
        let mut a = Tree::read(x.as_bytes()).unwrap();
        set(&mut a, Transition { kind: Kind::Wipe, dir: Direction::Down, ms: 1000 });
        let s = String::from_utf8(a.write()).unwrap();
        assert_eq!(s, "<p:sld xmlns:p='p' xmlns:mc='m'><p:cSld/><p:transition spd=\"slow\"><p:wipe dir=\"d\"/></p:transition><p:timing/></p:sld>");
        let t = read(&Node::read(s.as_bytes()).unwrap());
        assert_eq!((t.kind, t.dir, t.ms), (Kind::Wipe, Direction::Down, 1000));
        set(&mut a, Transition::default());
        assert!(!String::from_utf8(a.write()).unwrap().contains("transition"));
        // Advancing by itself, with or without a transition.
        set_advance(&mut a, Some(5000));
        let s = String::from_utf8(a.write()).unwrap();
        assert!(s.contains("<p:transition advTm=\"5000\"/>"), "{s}");
        set(&mut a, Transition { kind: Kind::Fade, dir: Direction::Left, ms: 700 });
        assert_eq!(advance(&a.root.to_node()), Some(5000));
        assert_eq!(read(&a.root.to_node()).kind, Kind::Fade);
        set(&mut a, Transition::default());
        assert_eq!(advance(&a.root.to_node()), Some(5000));
        set_advance(&mut a, None);
        assert!(!String::from_utf8(a.write()).unwrap().contains("transition"));
        assert_eq!(read(&Node::read(b"<sld><transition><randomBar/></transition></sld>").unwrap()).kind, Kind::Bars);
    }

    #[test]
    fn every_kind_comes_back() {
        let blank = "<p:sld xmlns:p='p'><p:cSld/><p:clrMapOvr/><p:timing/><p:extLst/></p:sld>";
        for (kind, _) in KINDS {
            let dirs = kind.directions();
            for ms in [500, 750, 1000, 1234] {
                for (dir, _) in dirs.iter().chain(dirs.is_empty().then_some(&(Direction::Left, ""))) {
                    let mut a = Tree::read(blank.as_bytes()).unwrap();
                    let t = Transition { kind, dir: *dir, ms };
                    set(&mut a, t);
                    let s = String::from_utf8(a.write()).unwrap();
                    let r = read(&Node::read(s.as_bytes()).unwrap());
                    if kind == Kind::Nothing {
                        assert!(!s.contains("transition"));
                        continue;
                    }
                    assert_eq!(r, t, "{s}");
                    assert!(s.find("clrMapOvr") < s.find("transition") && s.rfind("transition") < s.find("<p:timing"), "{s}");
                }
            }
        }
    }

    #[test]
    fn a_slide_that_a_click_does_not_leave() {
        let mut a = Tree::read(b"<p:sld xmlns:p='p'><p:cSld/><p:transition advClick='0' advTm='2000'/></p:sld>").unwrap();
        assert!(!by_click(&a.root.to_node()));
        // It was gone with the time, and when there was no transition to set.
        set_advance(&mut a, None);
        assert!(!by_click(&a.root.to_node()) && advance(&a.root.to_node()).is_none());
        set(&mut a, Transition { ms: 700, ..Default::default() });
        assert!(!by_click(&a.root.to_node()));
        set_by_click(&mut a, true);
        assert_eq!(String::from_utf8(a.write()).unwrap(), "<p:sld xmlns:p='p'><p:cSld/></p:sld>");
        set_by_click(&mut a, false);
        assert!(!by_click(&a.root.to_node()));
    }
    #[test]
    fn sound_and_unknown_kinds_stay() {
        // A transition not known here keeps what it is when only its length changes.
        let x = "<p:sld xmlns:p='p' xmlns:mc='m'><p:cSld/><mc:AlternateContent><mc:Choice Requires='p14' xmlns:p14='q'><p:transition spd='slow' p14:dur='1200' advClick='0'><p14:vortex dir='r'/></p:transition></mc:Choice><mc:Fallback><p:transition spd='slow' advClick='0'><p:fade/></p:transition></mc:Fallback></mc:AlternateContent></p:sld>";
        let mut a = Tree::read(x.as_bytes()).unwrap();
        let t = read(&a.root.to_node());
        set(&mut a, t);
        assert_eq!(String::from_utf8(a.write()).unwrap(), x);
        set(&mut a, Transition { ms: 2000, ..t });
        let s = String::from_utf8(a.write()).unwrap();
        assert!(s.contains("p14:vortex") && s.contains("2000"), "{s}");
        // The sound is there whatever the transition, and in both copies.
        set_sound(&mut a, Some(("rId7", "a<b.wav")));
        assert_eq!(sound(&a.root.to_node()), Some(("rId7".into(), "a<b.wav".into())));
        for kind in [Kind::Push, Kind::Nothing] {
            set(&mut a, Transition { kind, dir: Direction::Up, ms: 1300 });
            assert_eq!(sound(&a.root.to_node()).unwrap().0, "rId7");
            assert!(String::from_utf8(a.write()).unwrap().contains("advClick"));
        }
        // Until the next one, whatever the transition.
        assert!(!sound_loops(&a.root.to_node()));
        set_sound_loops(&mut a, true);
        set(&mut a, Transition { kind: Kind::Fade, dir: Direction::Left, ms: 900 });
        assert!(sound_loops(&a.root.to_node()) && String::from_utf8(a.write()).unwrap().contains("stSnd loop=\"1\""));
        set_sound_loops(&mut a, false);
        assert!(!String::from_utf8(a.write()).unwrap().contains("loop"));
        set_sound(&mut a, None);
        assert_eq!(sound(&a.root.to_node()), None);
    }
    /// Morph as PowerPoint writes it: read, kept as it is, changed and written again.
    #[test]
    fn morph_with_its_fade() {
        let x = "<p:sld xmlns:p='p' xmlns:mc='m'><p:cSld/><mc:AlternateContent><mc:Choice xmlns:p159='http://schemas.microsoft.com/office/powerpoint/2015/09/main' Requires='p159'><p:transition spd='slow' xmlns:p14='q' p14:dur='2000' advTm='3000'><p159:morph option='byWord'/></p:transition></mc:Choice><mc:Fallback><p:transition spd='slow' advTm='3000'><p:fade/></p:transition></mc:Fallback></mc:AlternateContent></p:sld>";
        let mut a = Tree::read(x.as_bytes()).unwrap();
        let t = read(&a.root.to_node());
        assert_eq!(t, Transition { kind: Kind::Morph(By::Word), dir: Direction::Left, ms: 2000 });
        set(&mut a, t);
        assert_eq!(String::from_utf8(a.write()).unwrap(), x);
        // Only the length.
        set(&mut a, Transition { ms: 900, ..t });
        assert_eq!(read(&a.root.to_node()).ms, 900);
        for (by, name, _) in By::ALL {
            set(&mut a, Transition { kind: Kind::Morph(by), ..t });
            let s = String::from_utf8(a.write()).unwrap();
            assert_eq!((s.matches("transition ").count(), s.matches("advTm").count(), s.matches("p159:morph").count()), (2, 2, 1), "{s}");
            assert!(s.contains(&format!("option=\"{name}\"")) && s.contains("Requires=\"p159\"") && s.contains("<p:fade/>"), "{s}");
            let n = Node::read(s.as_bytes()).unwrap();
            assert_eq!((read(&n), advance(&n)), (Transition { kind: Kind::Morph(by), ..t }, Some(3000)));
        }
    }
}
