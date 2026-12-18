//! Transitions between slides: the common ones are read, chosen and written.
use ooxml::arbol::{insertar, Arbol, Elem, Hijo};
use ooxml::xml::Nodo;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tipo {
    #[default]
    Ninguna,
    Desvanecer,
    Empujar,
    Barrido,
    Cubrir,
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
pub enum Dir {
    #[default]
    Izq,
    Der,
    Arr,
    Aba,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Transicion {
    pub tipo: Tipo,
    pub dir: Dir,
    /// Duration in milliseconds.
    pub ms: u32,
}
pub const TIPOS: [(Tipo, &str); 10] = [
    (Tipo::Ninguna, "Sin transición"),
    (Tipo::Desvanecer, "Desvanecer"),
    (Tipo::Empujar, "Empujar"),
    (Tipo::Barrido, "Barrido"),
    (Tipo::Cubrir, "Cubrir"),
    (Tipo::Uncover, "Descubrir"),
    (Tipo::Split, "Dividir"),
    (Tipo::Dissolve, "Disolver"),
    (Tipo::Zoom, "Zoom"),
    (Tipo::Shape, "Forma"),
];

fn dir(s: Option<&str>) -> Dir {
    match s {
        Some("r") => Dir::Der,
        Some("u") => Dir::Arr,
        Some("d") => Dir::Aba,
        _ => Dir::Izq,
    }
}

/// The transition of a slide, inside or outside an alternate content.
pub fn leer(sld: &Nodo) -> Transicion {
    let t = sld.hijo("transition").or_else(|| {
        sld.todos("AlternateContent").find_map(|a| a.hijo("Choice").and_then(|c| c.hijo("transition")).or_else(|| a.hijo("Fallback").and_then(|c| c.hijo("transition"))))
    });
    let Some(t) = t else { return Transicion::default() };
    let ms = t.num::<u32>("dur").filter(|d| *d > 0).unwrap_or(match t.atr("spd") {
        Some("slow") => 1000,
        Some("med") => 750,
        _ => 500,
    });
    let Some(e) = t.hijos.iter().find(|h| !matches!(&*h.nombre, "sndAc" | "extLst")) else { return Transicion { ms, ..Default::default() } };
    let tipo = match &*e.nombre {
        "cut" => Tipo::Ninguna,
        "push" => Tipo::Empujar,
        "wipe" => Tipo::Barrido,
        "cover" => Tipo::Cubrir,
        "pull" => Tipo::Uncover,
        "split" => Tipo::Split,
        "dissolve" => Tipo::Dissolve,
        "zoom" => Tipo::Zoom,
        "circle" | "diamond" | "plus" | "wedge" => Tipo::Shape,
        // The others are shown as the closest one we have.
        _ => Tipo::Desvanecer,
    };
    let d = match &*e.nombre {
        // By default, push goes up from the bottom.
        "push" if e.atr("dir").is_none() => Dir::Arr,
        // Split: left or right is vertical, up or down horizontal; left and up close in.
        "split" => match (e.atr("orient") == Some("horz"), e.atr("dir") == Some("in")) {
            (false, true) => Dir::Izq,
            (false, false) => Dir::Der,
            (true, true) => Dir::Arr,
            (true, false) => Dir::Aba,
        },
        _ => dir(e.atr("dir")),
    };
    Transicion { tipo, dir: d, ms: ms.clamp(50, 10_000) }
}

/// Sets the transition in a slide's tree, replacing whatever was there.
pub fn poner(a: &mut Arbol, t: Transicion) {
    // The automatic advance stays with the slide whatever its transition.
    let avance = avance(&a.raiz.a_nodo());
    poner_sin_avance(a, t);
    poner_avance(a, avance);
}
/// Seconds (in milliseconds) after which the slide goes on by itself in the show.
pub fn avance(sld: &Nodo) -> Option<u32> {
    let t = sld.hijo("transition").or_else(|| sld.todos("AlternateContent").find_map(|a| a.hijo("Fallback").and_then(|c| c.hijo("transition")).or_else(|| a.hijo("Choice").and_then(|c| c.hijo("transition")))))?;
    t.num::<u32>("advTm").map(|m| m.min(24 * 3600 * 1000))
}
/// Sets or removes the automatic advance, keeping the transition as it is.
pub fn poner_avance(a: &mut Arbol, ms: Option<u32>) {
    let pre = a.raiz.prefijo().to_string();
    let mut hay = false;
    a.raiz.recorrer_mut(&mut |e| {
        if e.es("transition") {
            hay = true;
            match ms {
                Some(m) => e.poner_atr("advTm", &m.to_string()),
                None => e.quitar_atr("advTm"),
            }
        }
    });
    if let (false, Some(m)) = (hay, ms) {
        let mut e = a.nuevo(&if pre.is_empty() { "transition".to_string() } else { format!("{pre}:transition") });
        e.poner_atr("advTm", &m.to_string());
        insertar(&mut a.raiz, e, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
    }
    // A transition left with nothing at all goes.
    if ms.is_none() {
        a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("transition") && e.hijos.is_empty() && e.atr("spd").is_none()));
    }
}
fn poner_sin_avance(a: &mut Arbol, t: Transicion) {
    let pre = a.raiz.prefijo().to_string();
    let n = |l: &str| if pre.is_empty() { l.to_string() } else { format!("{pre}:{l}") };
    let tiene = |e: &Elem| e.es("transition") || e.es("AlternateContent") && e.elems().any(|c| c.elems().any(|x| x.es("transition")));
    a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if tiene(e)));
    if t.tipo == Tipo::Ninguna {
        return;
    }
    let mut e = a.nuevo(&n("transition"));
    e.poner_atr("spd", if t.ms <= 500 { "fast" } else if t.ms <= 750 { "med" } else { "slow" });
    let (k, d) = match t.tipo {
        Tipo::Empujar => ("push", true),
        Tipo::Barrido => ("wipe", true),
        Tipo::Cubrir => ("cover", true),
        Tipo::Uncover => ("pull", true),
        Tipo::Split => ("split", false),
        Tipo::Dissolve => ("dissolve", false),
        Tipo::Zoom => ("zoom", false),
        Tipo::Shape => ("circle", false),
        _ => ("fade", false),
    };
    let mut c = a.nuevo(&n(k));
    if d {
        c.poner_atr("dir", match t.dir {
            Dir::Izq => "l",
            Dir::Der => "r",
            Dir::Arr => "u",
            Dir::Aba => "d",
        });
    }
    if t.tipo == Tipo::Split {
        c.poner_atr("orient", if matches!(t.dir, Dir::Arr | Dir::Aba) { "horz" } else { "vert" });
        c.poner_atr("dir", if matches!(t.dir, Dir::Izq | Dir::Arr) { "in" } else { "out" });
    }
    e.hijos.push(Hijo::E(c));
    insertar(&mut a.raiz, e, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn lee_y_escribe() {
        let x = "<p:sld xmlns:p='p' xmlns:mc='m'><p:cSld/><mc:AlternateContent><mc:Choice><p:transition spd='slow' p14:dur='1200'><p:push dir='r'/></p:transition></mc:Choice><mc:Fallback><p:transition><p:fade/></p:transition></mc:Fallback></mc:AlternateContent><p:timing/></p:sld>";
        let t = leer(&Nodo::leer(x.as_bytes()).unwrap());
        assert_eq!(t, Transicion { tipo: Tipo::Empujar, dir: Dir::Der, ms: 1200 });
        let mut a = Arbol::leer(x.as_bytes()).unwrap();
        poner(&mut a, Transicion { tipo: Tipo::Barrido, dir: Dir::Aba, ms: 1000 });
        let s = String::from_utf8(a.escribir()).unwrap();
        assert_eq!(s, "<p:sld xmlns:p='p' xmlns:mc='m'><p:cSld/><p:transition spd=\"slow\"><p:wipe dir=\"d\"/></p:transition><p:timing/></p:sld>");
        let t = leer(&Nodo::leer(s.as_bytes()).unwrap());
        assert_eq!((t.tipo, t.dir, t.ms), (Tipo::Barrido, Dir::Aba, 1000));
        poner(&mut a, Transicion::default());
        assert!(!String::from_utf8(a.escribir()).unwrap().contains("transition"));
        // Advancing by itself, with or without a transition.
        poner_avance(&mut a, Some(5000));
        let s = String::from_utf8(a.escribir()).unwrap();
        assert!(s.contains("<p:transition advTm=\"5000\"/>"), "{s}");
        poner(&mut a, Transicion { tipo: Tipo::Desvanecer, dir: Dir::Izq, ms: 700 });
        assert_eq!(avance(&a.raiz.a_nodo()), Some(5000));
        assert_eq!(leer(&a.raiz.a_nodo()).tipo, Tipo::Desvanecer);
        poner(&mut a, Transicion::default());
        assert_eq!(avance(&a.raiz.a_nodo()), Some(5000));
        poner_avance(&mut a, None);
        assert!(!String::from_utf8(a.escribir()).unwrap().contains("transition"));
        assert_eq!(leer(&Nodo::leer(b"<sld><transition><randomBar/></transition></sld>").unwrap()).tipo, Tipo::Desvanecer);
    }
}
