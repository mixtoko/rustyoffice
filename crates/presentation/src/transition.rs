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
}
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
pub const KINDS: [(Kind, &str); 10] = [
    (Kind::Nothing, "Sin transición"),
    (Kind::Fade, "Desvanecer"),
    (Kind::Push, "Empujar"),
    (Kind::Wipe, "Barrido"),
    (Kind::Cover, "Cubrir"),
    (Kind::Uncover, "Descubrir"),
    (Kind::Split, "Dividir"),
    (Kind::Dissolve, "Disolver"),
    (Kind::Zoom, "Zoom"),
    (Kind::Shape, "Forma"),
];

fn dir(s: Option<&str>) -> Direction {
    match s {
        Some("r") => Direction::Right,
        Some("u") => Direction::Up,
        Some("d") => Direction::Down,
        _ => Direction::Left,
    }
}

/// The transition of a slide, inside or outside an alternate content.
pub fn read(sld: &Node) -> Transition {
    let t = sld.child("transition").or_else(|| {
        sld.all_items("AlternateContent").find_map(|a| a.child("Choice").and_then(|c| c.child("transition")).or_else(|| a.child("Fallback").and_then(|c| c.child("transition"))))
    });
    let Some(t) = t else { return Transition::default() };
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
        "circle" | "diamond" | "plus" | "wedge" => Kind::Shape,
        // The others are shown as the closest one we have.
        _ => Kind::Fade,
    };
    let d = match &*e.name {
        // By default, push goes up from the bottom.
        "push" if e.attr("dir").is_none() => Direction::Up,
        // Split: left or right is vertical, up or down horizontal; left and up close in.
        "split" => match (e.attr("orient") == Some("horz"), e.attr("dir") == Some("in")) {
            (false, true) => Direction::Left,
            (false, false) => Direction::Right,
            (true, true) => Direction::Up,
            (true, false) => Direction::Down,
        },
        _ => dir(e.attr("dir")),
    };
    Transition { kind, dir: d, ms: ms.clamp(50, 10_000) }
}

/// Sets the transition in a slide's tree, replacing whatever was there.
pub fn set(a: &mut Tree, t: Transition) {
    // The automatic advance stays with the slide whatever its transition.
    let advance = advance(&a.root.to_node());
    set_without_advance(a, t);
    set_advance(a, advance);
}
/// Seconds (in milliseconds) after which the slide goes on by itself in the show.
pub fn advance(sld: &Node) -> Option<u32> {
    let t = sld.child("transition").or_else(|| sld.all_items("AlternateContent").find_map(|a| a.child("Fallback").and_then(|c| c.child("transition")).or_else(|| a.child("Choice").and_then(|c| c.child("transition")))))?;
    t.num::<u32>("advTm").map(|m| m.min(24 * 3600 * 1000))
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
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("transition") && e.children.is_empty() && e.attr("spd").is_none()));
    }
}
fn set_without_advance(a: &mut Tree, t: Transition) {
    let pre = a.root.prefix().to_string();
    let n = |l: &str| if pre.is_empty() { l.to_string() } else { format!("{pre}:{l}") };
    let has = |e: &Elem| e.is("transition") || e.is("AlternateContent") && e.elems().any(|c| c.elems().any(|x| x.is("transition")));
    a.root.children.retain(|h| !matches!(h, Child::E(e) if has(e)));
    if t.kind == Kind::Nothing {
        return;
    }
    let mut e = a.new(&n("transition"));
    e.set_attr("spd", if t.ms <= 500 { "fast" } else if t.ms <= 750 { "med" } else { "slow" });
    let (k, d) = match t.kind {
        Kind::Push => ("push", true),
        Kind::Wipe => ("wipe", true),
        Kind::Cover => ("cover", true),
        Kind::Uncover => ("pull", true),
        Kind::Split => ("split", false),
        Kind::Dissolve => ("dissolve", false),
        Kind::Zoom => ("zoom", false),
        Kind::Shape => ("circle", false),
        _ => ("fade", false),
    };
    let mut c = a.new(&n(k));
    if d {
        c.set_attr("dir", match t.dir {
            Direction::Left => "l",
            Direction::Right => "r",
            Direction::Up => "u",
            Direction::Down => "d",
        });
    }
    if t.kind == Kind::Split {
        c.set_attr("orient", if matches!(t.dir, Direction::Up | Direction::Down) { "horz" } else { "vert" });
        c.set_attr("dir", if matches!(t.dir, Direction::Left | Direction::Up) { "in" } else { "out" });
    }
    e.children.push(Child::E(c));
    insert(&mut a.root, e, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(read(&Node::read(b"<sld><transition><randomBar/></transition></sld>").unwrap()).kind, Kind::Fade);
    }
}
