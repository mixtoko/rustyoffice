//! Supporting the project: the donation link, the start banner and what About shows.
//! Emptying `DONATE_URL` removes every donate entry and the banner.
use crate::lang::tr;
use crate::{inside, Rect, Theme};
use render::{Fonts, Command};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Where people can support the project. Empty: no donate entry anywhere.
pub const DONATE_URL: &str = "https://ko-fi.com/mixtoko";
/// The release's version (`0.1.0-alpha`), set by the packaging workflow through
/// `RUSTYOFFICE_VERSION`; other builds show Cargo's version with `-dev`.
pub const VERSION: &str = match option_env!("RUSTYOFFICE_VERSION") {
    Some(v) => v,
    None => concat!(env!("CARGO_PKG_VERSION"), "-dev"),
};
pub const LICENSE: &str = env!("CARGO_PKG_LICENSE");
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// Text of every donate entry: launcher, top bar, Help, About and the banner.
pub const LABEL: &str = "Donar";
pub const BANNER_LINE_1: &str = "RustyOffice es una suite ofimática libre, hecha para ser rápida y ligera.";
pub const BANNER_LINE_2: &str = "Si te resulta útil, un donativo ayuda a seguir desarrollándola.";
const DONT_SHOW_AGAIN: &str = "No volver a mostrar";
/// Line of the settings file that turns the banner off for good.
const BANNER_OFF: &str = "aviso_donar=no";

/// Whether windows of this process start with the banner. Only the desktop start sets it,
/// from the settings it already reads; `--pdf`, tests and the rest leave it off.
static AT_START: AtomicBool = AtomicBool::new(false);

/// The link, if it may be opened: only web addresses, never files or programs.
pub fn link(url: &'static str) -> Option<&'static str> {
    let u = url.trim();
    let web = ["https://", "http://"].iter().any(|p| u.len() > p.len() && u.get(..p.len()).is_some_and(|s| s.eq_ignore_ascii_case(p)));
    (web && !u.chars().any(|c| c.is_whitespace() || c.is_control())).then_some(u)
}

/// Takes what matters here from the settings read at startup.
pub fn read_settings(text: &str) {
    AT_START.store(!banner_disabled(text), Relaxed);
}
/// For `--screenshot`, which reads no settings.
pub fn show_at_start(on: bool) {
    AT_START.store(on, Relaxed);
}
/// Whether a window starting now shows the banner. Not with another question: one at a time.
pub fn banner_at_start() -> bool {
    decide(DONATE_URL, AT_START.load(Relaxed) && !crate::ui::offer::pending())
}
fn decide(url: &'static str, wants: bool) -> bool {
    wants && link(url).is_some()
}
fn banner_disabled(text: &str) -> bool {
    text.lines().any(|l| l.trim() == BANNER_OFF)
}
/// The settings text with `line` instead of the lines `es` matches; the rest stays.
pub fn replace_setting(old: &str, es: impl Fn(&str) -> bool, line: &str) -> String {
    let mut s: String = old.lines().filter(|l| !l.trim().is_empty() && !es(l.trim())).map(|l| format!("{l}\n")).collect();
    s += line;
    s.push('\n');
    s
}
/// Remembers «No volver a mostrar» in the settings file read at startup. Not in tests.
pub fn dont_show_again() {
    if cfg!(test) {
        return;
    }
    if let Some(p) = crate::theme_setting_path() {
        save_banner_off(&p);
    }
}
fn save_banner_off(p: &Path) {
    let old = std::fs::read_to_string(p).unwrap_or_default();
    let _ = p.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(p, replace_setting(&old, |l| l == BANNER_OFF, BANNER_OFF));
}

// ---------- Banner ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece {
    Donate,
    DontShow,
    Close,
}

/// What a banner says: its text, its button and its link.
pub struct Band {
    pub lines: [&'static str; 2],
    pub main: &'static str,
    pub link: &'static str,
}
pub const DONATIONS: Band = Band { lines: [BANNER_LINE_1, BANNER_LINE_2], main: LABEL, link: DONT_SHOW_AGAIN };

const SIZE: f32 = 13.;
const LINK_SIZE: f32 = 12.5;
const MARGIN: f32 = 16.;

/// Text on one line, on two, or two with the buttons underneath, depending on `w`.
fn rows(f: &mut Fonts, band: &Band, w: f32) -> u8 {
    let c = f.find("Carlito", false, false);
    let [one, other] = band.lines.map(|s| f.width(&c, tr(s)));
    let single = one + f.width(&c, " ") + other;
    let two = one.max(other);
    let b = buttons(f, band) + 2. * MARGIN + 16.;
    if single * SIZE + b <= w {
        1
    } else if two * SIZE + b <= w {
        2
    } else {
        3
    }
}
/// Button, link and ✕, with their gaps.
fn buttons(f: &mut Fonts, band: &Band) -> f32 {
    let c = f.find("Carlito", false, false);
    f.width(&c, tr(band.main)) * SIZE + 24. + 14. + f.width(&c, tr(band.link)) * LINK_SIZE + 10. + 24.
}
/// Height of the banner for a width.
pub fn height(f: &mut Fonts, band: &Band, w: f32) -> f32 {
    match rows(f, band, w) {
        1 => 36.,
        2 => 50.,
        _ => 82.,
    }
}
fn label(o: &mut Vec<Command>, f: &mut Fonts, s: &str, x: f32, y: f32, size: f32, color: u32, max: f32) -> f32 {
    let c = f.find("Carlito", false, false);
    let mut shape = f.shape_text(&c, s);
    if shape.width * size > max {
        let mut b = shape.byte_at(((max - size * 0.8) / size).max(0.)).min(s.len());
        while !s.is_char_boundary(b) {
            b -= 1;
        }
        shape = f.shape_text(&c, &format!("{}…", s[..b].trim_end()));
    }
    let w = shape.width * size;
    // Under any menu or dialog: before the first button.
    crate::ui::access::text(&shape.text, x, y, w, size, 0);
    o.push(Command::Text { x, y: y + c.x_height * size * 0.62, size, color, shape, rotation: 0. });
    w
}
/// Draws the banner in `[x, y, w, height(w)]` and says where each piece is.
#[allow(clippy::too_many_arguments)]
pub fn paint(o: &mut Vec<Command>, f: &mut Fonts, band: &Band, x: f32, y: f32, w: f32, mouse: (f32, f32), t: &Theme) -> Vec<(Rect, Piece)> {
    let n = rows(f, band, w);
    let h = height(f, band, w);
    o.push(Command::Rect { x, y, w, h, color: t.active_header });
    o.push(Command::Rect { x, y: y + h - 1., w, h: 1., color: t.line });
    let mut areas = vec![];
    // ✕ always at the top right.
    let q = [x + w - 32., y + if n == 3 { 6. } else { (h - 24.) / 2. }, 24., 24.];
    if inside(q, mouse.0, mouse.1) {
        o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.over });
    }
    for s in [1., -1.] {
        let (cx, cy, r) = (q[0] + 12., q[1] + 12., 4.5);
        o.push(Command::Line { x0: cx - r, y0: cy - r * s, x1: cx + r, y1: cy + r * s, thickness: 1.4, color: t.text, dash: render::Dash::Solid });
    }
    areas.push((q, Piece::Close));
    let max_text_width = if n == 3 { w - 2. * MARGIN - 32. } else { w - 2. * MARGIN - buttons(f, band) - 16. };
    let x0 = x + MARGIN;
    match n {
        1 => {
            label(o, f, &format!("{} {}", tr(band.lines[0]), tr(band.lines[1])), x0, y + h / 2., SIZE, t.text, max_text_width);
        }
        _ => {
            label(o, f, tr(band.lines[0]), x0, y + 16., SIZE, t.text, max_text_width);
            label(o, f, tr(band.lines[1]), x0, y + 34., SIZE, t.text, max_text_width);
        }
    }
    // Button and link: on the right, or on their own row underneath.
    let (mut bx, by) = if n == 3 { (x0, y + 50.) } else { (q[0] - 10. - (buttons(f, band) - 24. - 10.), y + (h - 26.) / 2.) };
    let c = f.find("Carlito", false, false);
    let wd = f.width(&c, tr(band.main)) * SIZE + 24.;
    let d = [bx, by, wd, 26.];
    let over = inside(d, mouse.0, mouse.1);
    o.push(Command::Rect { x: d[0], y: d[1], w: d[2], h: d[3], color: t.accent });
    if over {
        o.extend(render::frame(d[0], d[1], d[2], d[3], 1., t.text));
    }
    label(o, f, tr(band.main), bx + 12., by + 13., SIZE, 0xFFFFFF, wd);
    areas.push((d, Piece::Donate));
    bx += wd + 14.;
    let wn = f.width(&c, tr(band.link)) * LINK_SIZE;
    let e = [bx - 4., by, wn + 8., 26.];
    let color = if inside(e, mouse.0, mouse.1) { t.accent } else { t.muted };
    label(o, f, tr(band.link), bx, by + 13., LINK_SIZE, color, wn + 1.);
    o.push(Command::Rect { x: bx, y: by + 20., w: wn, h: 1., color });
    areas.push((e, Piece::DontShow));
    areas
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_web() {
        assert_eq!(link(DONATE_URL), Some("https://ko-fi.com/mixtoko"));
        assert_eq!(link(REPOSITORY), Some("https://github.com/mixtoko/rustyoffice"));
        assert_eq!(link(""), None);
        assert_eq!(link("  "), None);
        assert_eq!(link("https://"), None);
        assert_eq!(link("HTTP://x.org"), Some("HTTP://x.org"));
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "mailto:a@b.c", "/usr/bin/xterm", "https://a b"] {
            assert_eq!(link(bad), None, "{bad}");
        }
        assert_eq!(LICENSE, "MPL-2.0");
    }
    #[test]
    fn banner_follows_settings_and_link() {
        // Shown on start unless dismissed for good, and never without a link.
        assert!(decide(DONATE_URL, !banner_disabled("")));
        assert!(decide(DONATE_URL, !banner_disabled("oscuro\n")));
        assert!(!decide(DONATE_URL, !banner_disabled("claro\naviso_donar=no\n")));
        assert!(!decide("", true));
        // Without the desktop start (tests, --pdf), never.
        assert!(!banner_at_start());
    }
    #[test]
    fn dont_show_again_is_saved_without_touching_theme() {
        let d = testdir::TempDir::new("support");
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("rustyoffice/tema");
        save_banner_off(&p);
        assert!(banner_disabled(&std::fs::read_to_string(&p).unwrap()));
        std::fs::write(&p, "oscuro\n").unwrap();
        save_banner_off(&p);
        save_banner_off(&p);
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(t, "oscuro\naviso_donar=no\n");
        // Changing the theme afterwards keeps it.
        let t = replace_setting(&t, |l| l == "oscuro" || l == "claro", "claro");
        assert_eq!(t, "aviso_donar=no\nclaro\n");
        assert!(banner_disabled(&t));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn banner_fits_any_width() {
        let mut f = Fonts::default();
        for band in [&DONATIONS, &crate::ui::offer::BAND] {
            let mut heights = vec![];
            for w in [300., 520., 760., 1180., 1800.] {
                let mut o = vec![];
                let z = paint(&mut o, &mut f, band, 0., 100., w, (-1., -1.), &crate::LIGHT);
                let h = height(&mut f, band, w);
                heights.push(h);
                assert_eq!(z.iter().map(|z| z.1).collect::<Vec<_>>(), [Piece::Close, Piece::Donate, Piece::DontShow]);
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
            assert!(heights.windows(2).all(|a| a[0] >= a[1]), "wider is never taller: {heights:?}");
            assert_eq!(heights.last(), Some(&36.));
        }
    }
}
