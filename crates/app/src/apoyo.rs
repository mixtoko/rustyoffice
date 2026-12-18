//! Supporting the project: the donation link, the start banner and what About shows.
//! Emptying `DONAR` removes every donate entry and the banner.
use crate::{dentro, Caja, Tema};
use dibujo::{Fuentes, Orden};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Where people can support the project. Empty: no donate entry anywhere.
pub const DONAR: &str = "https://ko-fi.com/mixtoko";
/// The release's version (`0.1.0-alpha`), set by the packaging workflow through
/// `RUSTYOFFICE_VERSION`; other builds show Cargo's version with `-dev`.
pub const VERSION: &str = match option_env!("RUSTYOFFICE_VERSION") {
    Some(v) => v,
    None => concat!(env!("CARGO_PKG_VERSION"), "-dev"),
};
pub const LICENCIA: &str = env!("CARGO_PKG_LICENSE");
pub const REPOSITORIO: &str = env!("CARGO_PKG_REPOSITORY");
/// Text of every donate entry: launcher, top bar, Help, About and the banner.
pub const ROTULO: &str = "Donar";
pub const AVISO_1: &str = "RustyOffice es una suite ofimática libre, hecha para ser rápida y ligera.";
pub const AVISO_2: &str = "Si te resulta útil, un donativo ayuda a seguir desarrollándola.";
const NO_MOSTRAR: &str = "No volver a mostrar";
/// Line of the settings file that turns the banner off for good.
const SIN_AVISO: &str = "aviso_donar=no";

/// Whether windows of this process start with the banner. Only the desktop start sets it,
/// from the settings it already reads; `--pdf`, tests and the rest leave it off.
static AL_EMPEZAR: AtomicBool = AtomicBool::new(false);

/// The link, if it may be opened: only web addresses, never files or programs.
pub fn enlace(url: &'static str) -> Option<&'static str> {
    let u = url.trim();
    let web = ["https://", "http://"].iter().any(|p| u.len() > p.len() && u.get(..p.len()).is_some_and(|s| s.eq_ignore_ascii_case(p)));
    (web && !u.chars().any(|c| c.is_whitespace() || c.is_control())).then_some(u)
}

/// Takes what matters here from the settings read at startup.
pub fn leer_ajustes(texto: &str) {
    AL_EMPEZAR.store(!sin_aviso(texto), Relaxed);
}
/// For `--captura`, which reads no settings.
pub fn mostrar_al_empezar(si: bool) {
    AL_EMPEZAR.store(si, Relaxed);
}
/// Whether a window starting now shows the banner.
pub fn aviso_al_empezar() -> bool {
    decidir(DONAR, AL_EMPEZAR.load(Relaxed))
}
fn decidir(url: &'static str, quiere: bool) -> bool {
    quiere && enlace(url).is_some()
}
fn sin_aviso(texto: &str) -> bool {
    texto.lines().any(|l| l.trim() == SIN_AVISO)
}
/// The settings text with `linea` instead of the lines `es` matches; the rest stays.
pub fn cambiar_ajuste(viejo: &str, es: impl Fn(&str) -> bool, linea: &str) -> String {
    let mut s: String = viejo.lines().filter(|l| !l.trim().is_empty() && !es(l.trim())).map(|l| format!("{l}\n")).collect();
    s += linea;
    s.push('\n');
    s
}
/// Remembers «No volver a mostrar» in the settings file read at startup. Not in tests.
pub fn no_volver_a_mostrar() {
    if cfg!(test) {
        return;
    }
    if let Some(p) = crate::ajuste_tema() {
        guardar_sin_aviso(&p);
    }
}
fn guardar_sin_aviso(p: &Path) {
    let viejo = std::fs::read_to_string(p).unwrap_or_default();
    let _ = p.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(p, cambiar_ajuste(&viejo, |l| l == SIN_AVISO, SIN_AVISO));
}

// ---------- Banner ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pieza {
    Donar,
    NoMostrar,
    Cerrar,
}

const TAM: f32 = 13.;
const TAM_ENLACE: f32 = 12.5;
const MARGEN: f32 = 16.;

/// Text on one line, on two, or two with the buttons underneath, depending on `w`.
fn filas(f: &mut Fuentes, w: f32) -> u8 {
    let c = f.buscar("Carlito", false, false);
    let una = f.ancho(&c, AVISO_1) + f.ancho(&c, " ") + f.ancho(&c, AVISO_2);
    let dos = f.ancho(&c, AVISO_1).max(f.ancho(&c, AVISO_2));
    let b = botones(f) + 2. * MARGEN + 16.;
    if una * TAM + b <= w {
        1
    } else if dos * TAM + b <= w {
        2
    } else {
        3
    }
}
/// Donate button, link and ✕, with their gaps.
fn botones(f: &mut Fuentes) -> f32 {
    let c = f.buscar("Carlito", false, false);
    f.ancho(&c, ROTULO) * TAM + 24. + 14. + f.ancho(&c, NO_MOSTRAR) * TAM_ENLACE + 10. + 24.
}
/// Height of the banner for a width.
pub fn alto(f: &mut Fuentes, w: f32) -> f32 {
    match filas(f, w) {
        1 => 36.,
        2 => 50.,
        _ => 82.,
    }
}
fn rotulo(o: &mut Vec<Orden>, f: &mut Fuentes, s: &str, x: f32, y: f32, tam: f32, color: u32, max: f32) -> f32 {
    let c = f.buscar("Carlito", false, false);
    let mut forma = f.formar(&c, s);
    if forma.ancho * tam > max {
        let mut b = forma.byte_en(((max - tam * 0.8) / tam).max(0.)).min(s.len());
        while !s.is_char_boundary(b) {
            b -= 1;
        }
        forma = f.formar(&c, &format!("{}…", s[..b].trim_end()));
    }
    let w = forma.ancho * tam;
    o.push(Orden::Texto { x, y: y + c.altura_x * tam * 0.62, tam, color, forma, giro: 0. });
    w
}
/// Draws the banner in `[x, y, w, alto(w)]` and says where each piece is.
#[allow(clippy::too_many_arguments)]
pub fn pintar(o: &mut Vec<Orden>, f: &mut Fuentes, x: f32, y: f32, w: f32, raton: (f32, f32), t: &Tema) -> Vec<(Caja, Pieza)> {
    let n = filas(f, w);
    let h = alto(f, w);
    o.push(Orden::Rect { x, y, w, h, color: t.cabecera_activa });
    o.push(Orden::Rect { x, y: y + h - 1., w, h: 1., color: t.linea });
    let mut zonas = vec![];
    // ✕ always at the top right.
    let q = [x + w - 32., y + if n == 3 { 6. } else { (h - 24.) / 2. }, 24., 24.];
    if dentro(q, raton.0, raton.1) {
        o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.encima });
    }
    for s in [1., -1.] {
        let (cx, cy, r) = (q[0] + 12., q[1] + 12., 4.5);
        o.push(Orden::Linea { x0: cx - r, y0: cy - r * s, x1: cx + r, y1: cy + r * s, grosor: 1.4, color: t.texto, patron: dibujo::Patron::Continuo });
    }
    zonas.push((q, Pieza::Cerrar));
    let texto_max = if n == 3 { w - 2. * MARGEN - 32. } else { w - 2. * MARGEN - botones(f) - 16. };
    let x0 = x + MARGEN;
    match n {
        1 => {
            rotulo(o, f, &format!("{AVISO_1} {AVISO_2}"), x0, y + h / 2., TAM, t.texto, texto_max);
        }
        _ => {
            rotulo(o, f, AVISO_1, x0, y + 16., TAM, t.texto, texto_max);
            rotulo(o, f, AVISO_2, x0, y + 34., TAM, t.texto, texto_max);
        }
    }
    // Donate button and link: on the right, or on their own row underneath.
    let (mut bx, by) = if n == 3 { (x0, y + 50.) } else { (q[0] - 10. - (botones(f) - 24. - 10.), y + (h - 26.) / 2.) };
    let c = f.buscar("Carlito", false, false);
    let wd = f.ancho(&c, ROTULO) * TAM + 24.;
    let d = [bx, by, wd, 26.];
    let encima = dentro(d, raton.0, raton.1);
    o.push(Orden::Rect { x: d[0], y: d[1], w: d[2], h: d[3], color: t.acento });
    if encima {
        o.extend(dibujo::marco(d[0], d[1], d[2], d[3], 1., t.texto));
    }
    rotulo(o, f, ROTULO, bx + 12., by + 13., TAM, 0xFFFFFF, wd);
    zonas.push((d, Pieza::Donar));
    bx += wd + 14.;
    let wn = f.ancho(&c, NO_MOSTRAR) * TAM_ENLACE;
    let e = [bx - 4., by, wn + 8., 26.];
    let color = if dentro(e, raton.0, raton.1) { t.acento } else { t.tenue };
    rotulo(o, f, NO_MOSTRAR, bx, by + 13., TAM_ENLACE, color, wn + 1.);
    o.push(Orden::Rect { x: bx, y: by + 20., w: wn, h: 1., color });
    zonas.push((e, Pieza::NoMostrar));
    zonas
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn solo_web() {
        assert_eq!(enlace(DONAR), Some("https://ko-fi.com/mixtoko"));
        assert_eq!(enlace(REPOSITORIO), Some("https://github.com/mixtoko/rustyoffice"));
        assert_eq!(enlace(""), None);
        assert_eq!(enlace("  "), None);
        assert_eq!(enlace("https://"), None);
        assert_eq!(enlace("HTTP://x.org"), Some("HTTP://x.org"));
        for malo in ["file:///etc/passwd", "javascript:alert(1)", "mailto:a@b.c", "/usr/bin/xterm", "https://a b"] {
            assert_eq!(enlace(malo), None, "{malo}");
        }
        assert_eq!(LICENCIA, "MPL-2.0");
    }
    #[test]
    fn aviso_segun_ajustes_y_enlace() {
        // Shown on start unless dismissed for good, and never without a link.
        assert!(decidir(DONAR, !sin_aviso("")));
        assert!(decidir(DONAR, !sin_aviso("oscuro\n")));
        assert!(!decidir(DONAR, !sin_aviso("claro\naviso_donar=no\n")));
        assert!(!decidir("", true));
        // Without the desktop start (tests, --pdf), never.
        assert!(!aviso_al_empezar());
    }
    #[test]
    fn no_volver_a_mostrar_se_guarda_sin_tocar_el_tema() {
        let d = std::env::temp_dir().join(format!("oficina-apoyo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("rustyoffice/tema");
        guardar_sin_aviso(&p);
        assert!(sin_aviso(&std::fs::read_to_string(&p).unwrap()));
        std::fs::write(&p, "oscuro\n").unwrap();
        guardar_sin_aviso(&p);
        guardar_sin_aviso(&p);
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(t, "oscuro\naviso_donar=no\n");
        // Changing the theme afterwards keeps it.
        let t = cambiar_ajuste(&t, |l| l == "oscuro" || l == "claro", "claro");
        assert_eq!(t, "aviso_donar=no\nclaro\n");
        assert!(sin_aviso(&t));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn el_aviso_cabe_en_cualquier_ancho() {
        let mut f = Fuentes::default();
        let mut alturas = vec![];
        for w in [300., 520., 760., 1180., 1800.] {
            let mut o = vec![];
            let z = pintar(&mut o, &mut f, 0., 100., w, (-1., -1.), &crate::CLARO);
            let h = alto(&mut f, w);
            alturas.push(h);
            assert_eq!(z.iter().map(|z| z.1).collect::<Vec<_>>(), [Pieza::Cerrar, Pieza::Donar, Pieza::NoMostrar]);
            for (c, p) in &z {
                assert!(c[0] >= 0. && c[0] + c[2] <= w + 0.5 && c[1] >= 100. && c[1] + c[3] <= 100. + h, "{p:?} out of the banner at {w}: {c:?}");
            }
            // Pieces do not overlap.
            for (i, a) in z.iter().enumerate() {
                for b in &z[i + 1..] {
                    assert!(a.0[0] + a.0[2] <= b.0[0] || b.0[0] + b.0[2] <= a.0[0] || a.0[1] + a.0[3] <= b.0[1] || b.0[1] + b.0[3] <= a.0[1], "{:?} {:?} at {w}", a.1, b.1);
                }
            }
        }
        assert!(alturas.windows(2).all(|a| a[0] >= a[1]), "wider is never taller: {alturas:?}");
        assert_eq!(alturas.last(), Some(&36.));
    }
}
