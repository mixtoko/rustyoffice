//! Transiciones entre diapositivas: las corrientes se leen, se eligen y se escriben.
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
}
/// Hacia dónde se mueve lo que entra.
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
    /// Duración en milisegundos.
    pub ms: u32,
}
pub const TIPOS: [(Tipo, &str); 5] = [(Tipo::Ninguna, "Sin transición"), (Tipo::Desvanecer, "Desvanecer"), (Tipo::Empujar, "Empujar"), (Tipo::Barrido, "Barrido"), (Tipo::Cubrir, "Cubrir")];

fn dir(s: Option<&str>) -> Dir {
    match s {
        Some("r") => Dir::Der,
        Some("u") => Dir::Arr,
        Some("d") => Dir::Aba,
        _ => Dir::Izq,
    }
}

/// La transición de una diapositiva, dentro o fuera de un contenido alternativo.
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
        // Las demás se ven como la más parecida a todas.
        _ => Tipo::Desvanecer,
    };
    let d = match &*e.nombre {
        // Por omisión, empujar sube desde abajo.
        "push" if e.atr("dir").is_none() => Dir::Arr,
        _ => dir(e.atr("dir")),
    };
    Transicion { tipo, dir: d, ms: ms.clamp(50, 10_000) }
}

/// Pone la transición en el árbol de una diapositiva, sustituyendo la que hubiera.
pub fn poner(a: &mut Arbol, t: Transicion) {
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
        assert_eq!(leer(&Nodo::leer(b"<sld><transition><randomBar/></transition></sld>").unwrap()).tipo, Tipo::Desvanecer);
    }
}
