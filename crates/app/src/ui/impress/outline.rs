//! Outline view: the title and main text of every slide as an editable list of lines. Enter in
//! a title starts a new slide, Tab and Shift+Tab change a line's level (a title demoted joins the
//! slide before; a first-level line promoted starts a new slide), and every change goes to the
//! slide at once, one undo step per slide while typing.
use super::mas::Modo;
use super::*;
use presentacion::edicion::{OutlineSlide, MAX_OUTLINE_LEVEL};

const TITLE_SIZE: f32 = 17.;
const BODY_SIZE: f32 = 14.;
const LEFT: f32 = 64.;
const INDENT: f32 = 26.;
/// Layout of a new slide: title and content.
const NEW_LAYOUT: usize = 1;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::interfaz) struct Line {
    pub slide: usize,
    /// The slide's title; otherwise a paragraph of its main text.
    pub title: bool,
    pub level: u8,
    pub text: String,
}
#[derive(Default)]
pub(in crate::interfaz) struct OutlineView {
    pub lines: Vec<Line>,
    /// Slide versions the lines come from.
    built: Vec<u64>,
    /// Slides with no title or no main text placeholder.
    no_title: Vec<bool>,
    no_body: Vec<bool>,
    /// Line and character of the cursor.
    pub cur: (usize, usize),
    scroll: f32,
    /// Top of each line as drawn, and the area.
    tops: Vec<(usize, f32, f32)>,
    area: Caja,
}

impl OutlineView {
    /// Shows an empty first line in the main text of slide `s` if it has none, with the cursor.
    fn empty_line(&mut self, s: usize, level: u8) -> Option<usize> {
        if self.no_body.get(s).copied().unwrap_or(true) {
            return None;
        }
        let t = self.lines.iter().position(|l| l.slide == s && l.title)?;
        if !self.lines.get(t + 1).is_some_and(|l| l.slide == s) {
            self.lines.insert(t + 1, Line { slide: s, title: false, level, text: String::new() });
            self.cur = (t + 1, 0);
        }
        Some(t + 1)
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}
fn byte(s: &str, c: usize) -> usize {
    s.char_indices().nth(c).map_or(s.len(), |x| x.0)
}

impl VistaLaminas {
    fn outline_ready(&mut self) {
        let Some(e) = self.editor.as_mut() else { return };
        let ver = e.versiones();
        let o = &mut self.extra.outline;
        if o.built == ver {
            return;
        }
        // A body line being edited that is now empty is no paragraph of the file: it stays shown.
        let antes = o.lines.get(o.cur.0).filter(|l| !l.title).map(|l| (l.slide, l.level));
        o.lines.clear();
        (o.no_title, o.no_body) = (vec![], vec![]);
        for k in 0..e.num() {
            let s = e.outline(k);
            o.no_title.push(s.title.is_none());
            o.no_body.push(s.body.is_none());
            o.lines.push(Line { slide: k, title: true, level: 0, text: s.title.unwrap_or_default() });
            for (level, text) in s.body.unwrap_or_default() {
                o.lines.push(Line { slide: k, title: false, level, text });
            }
        }
        o.built = ver;
        if let Some((s, level)) = antes {
            o.empty_line(s, level);
        }
        o.cur.0 = o.cur.0.min(o.lines.len().saturating_sub(1));
        o.cur.1 = o.cur.1.min(o.lines.get(o.cur.0).map_or(0, |l| chars(&l.text)));
    }
    /// The lines of one slide as its outline.
    fn outline_of(&self, k: usize) -> OutlineSlide {
        let o = &self.extra.outline;
        let v: Vec<&Line> = o.lines.iter().filter(|l| l.slide == k).collect();
        OutlineSlide {
            title: (!o.no_title.get(k).copied().unwrap_or(true)).then(|| v.iter().find(|l| l.title).map(|l| l.text.clone()).unwrap_or_default()),
            body: (!o.no_body.get(k).copied().unwrap_or(true)).then(|| v.iter().filter(|l| !l.title).map(|l| (l.level, l.text.clone())).collect()),
        }
    }
    /// Sends the lines of slide `k` to the editor.
    fn outline_commit(&mut self, k: usize, typing: bool) -> Result<(), String> {
        let o = self.outline_of(k);
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        if !typing {
            e.cerrar_grupo();
        }
        e.set_outline(k, &o, typing)
    }
    pub(super) fn paint_outline(&mut self, l: &mut Lienzo, pintor: &mut Pintor, f: &mut Fuentes, area: Caja, e: f32, t: &Tema) {
        self.outline_ready();
        let [x, y, w, h] = area;
        self.sitio = Sitio { panel: [x, y, 0., h], lienzo: area, notas: [x, y + h, w, 0.], ox: x, oy: y, k: 0., mini: (0., 0.), paso: 0. };
        l.rect(x * e, y * e, w * e, h * e, t.campo);
        let normal = f.buscar("Carlito", false, false);
        let negrita = f.buscar("Carlito", true, false);
        let o = &mut self.extra.outline;
        o.area = area;
        o.tops.clear();
        // The cursor's line in view.
        let alto = |l: &Line| if l.title { TITLE_SIZE * 1.9 } else { BODY_SIZE * 1.6 };
        let mut yy = 16.;
        let mut ycur = (0., 0.);
        for (k, ln) in o.lines.iter().enumerate() {
            if ln.title && k > 0 {
                yy += 8.;
            }
            if k == o.cur.0 {
                ycur = (yy, alto(ln));
            }
            yy += alto(ln);
        }
        if ycur.0 - o.scroll < 0. {
            o.scroll = ycur.0 - 8.;
        } else if ycur.0 + ycur.1 - o.scroll > h {
            o.scroll = ycur.0 + ycur.1 - h + 8.;
        }
        o.scroll = o.scroll.clamp(0., (yy + 16. - h).max(0.));
        let mut ord = vec![];
        let mut yy = y + 16. - o.scroll;
        for (k, ln) in o.lines.iter().enumerate() {
            if ln.title && k > 0 {
                yy += 8.;
            }
            let hl = alto(ln);
            if yy > y + h {
                break;
            }
            let visible = yy + hl >= y;
            let (tam, cara) = if ln.title { (TITLE_SIZE, &negrita) } else { (BODY_SIZE, &normal) };
            let x0 = x + LEFT + if ln.title { 0. } else { INDENT * (ln.level as f32 + 1.) };
            let base = yy + hl / 2. + tam * 0.35;
            if visible {
                if ln.title {
                    let num = f.formar(&normal, &(ln.slide + 1).to_string());
                    ord.push(Orden::Texto { x: x + 14., y: base, tam: 12., color: t.tenue, forma: num, giro: 0. });
                    ord.push(Orden::Rect { x: x + 34., y: base - 11., w: 18., h: 12., color: t.linea });
                } else {
                    let p = f.formar(&normal, "•");
                    ord.push(Orden::Texto { x: x0 - 14., y: base, tam, color: t.texto, forma: p, giro: 0. });
                }
                let vacio = ln.title && ln.text.is_empty() && o.no_title.get(ln.slide).copied().unwrap_or(false);
                let s = if vacio { crate::idioma::tr("(sin título)").to_string() } else { ln.text.clone() };
                let forma = f.formar(cara, &s);
                ord.push(Orden::Texto { x: x0, y: base, tam, color: if vacio { t.tenue } else { t.texto }, forma, giro: 0. });
                if k == o.cur.0 {
                    let antes = f.formar(cara, &ln.text[..byte(&ln.text, o.cur.1)]);
                    ord.push(Orden::Rect { x: x0 + antes.ancho * tam, y: base - tam * 0.9, w: 1.5, h: tam * 1.15, color: t.acento });
                }
            }
            o.tops.push((k, yy, hl));
            yy += hl;
        }
        l.meter_recorte(x * e, y * e, w * e, h * e);
        pintor.pintar(l, &ord, e, 0., 0.);
        l.sacar_recorte();
    }
}

impl App {
    fn outline_view(&mut self) -> Option<&mut VistaLaminas> {
        self.laminas().filter(|v| v.extra.modo == Modo::Outline)
    }
    /// Click in the outline: the cursor goes there.
    pub(super) fn outline_click(&mut self, x: f32, y: f32) -> Option<()> {
        let f = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return None };
        if v.extra.modo != Modo::Outline {
            return None;
        }
        let o = &mut v.extra.outline;
        let Some(&(k, _, _)) = o.tops.iter().find(|(_, t, h)| y >= *t && y < t + h).or(o.tops.last().filter(|(_, t, _)| y >= *t)) else { return Some(()) };
        let ln = &o.lines[k];
        let cara = f.buscar("Carlito", ln.title, false);
        let tam = if ln.title { TITLE_SIZE } else { BODY_SIZE };
        let x0 = o.area[0] + LEFT + if ln.title { 0. } else { INDENT * (ln.level as f32 + 1.) };
        // The gap between characters nearest to the click.
        let mut c = chars(&ln.text);
        let mut antes = 0.;
        for (n, (b, ch)) in ln.text.char_indices().enumerate() {
            let w = f.formar(&cara, &ln.text[..b + ch.len_utf8()]).ancho * tam;
            if x < x0 + (antes + w) / 2. {
                c = n;
                break;
            }
            antes = w;
        }
        o.cur = (k, c);
        let s = ln.slide;
        v.actual = s.min(v.num().saturating_sub(1));
        Some(())
    }
    pub(super) fn outline_wheel(&mut self, dy: f64) -> Option<()> {
        let v = self.outline_view()?;
        v.extra.outline.scroll = (v.extra.outline.scroll + dy as f32).max(0.);
        Some(())
    }
    /// A key in the outline; None if it is not shown.
    pub(super) fn outline_key(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<bool> {
        let v = self.outline_view()?;
        v.outline_ready();
        if v.extra.outline.lines.is_empty() {
            return Some(false);
        }
        let r = match self.outline_edit(k, m, texto) {
            Ok(r) => r,
            Err(e) => {
                self.anotar(e);
                true
            }
        };
        if let Some(v) = self.outline_view() {
            let o = &v.extra.outline;
            if let Some(ln) = o.lines.get(o.cur.0) {
                v.actual = ln.slide.min(v.num().saturating_sub(1));
            }
        }
        Some(r)
    }
    fn outline_edit(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Result<bool, String> {
        let Some(v) = self.outline_view() else { return Ok(false) };
        let o = &mut v.extra.outline;
        let (li, c) = o.cur;
        let ln = o.lines[li].clone();
        let n = chars(&ln.text);
        let nl = o.lines.len();
        match k {
            Tecla::Esc => {
                v.extra.modo = Modo::Normal;
                return Ok(true);
            }
            Tecla::Izq if c > 0 => o.cur.1 -= 1,
            Tecla::Izq if li > 0 => o.cur = (li - 1, chars(&o.lines[li - 1].text)),
            Tecla::Der if c < n => o.cur.1 += 1,
            Tecla::Der if li + 1 < nl => o.cur = (li + 1, 0),
            Tecla::Arr if li > 0 => o.cur = (li - 1, c.min(chars(&o.lines[li - 1].text))),
            Tecla::Aba if li + 1 < nl => o.cur = (li + 1, c.min(chars(&o.lines[li + 1].text))),
            Tecla::Inicio => o.cur = if m.ctrl { (0, 0) } else { (li, 0) },
            Tecla::Fin => o.cur = if m.ctrl { (nl - 1, chars(&o.lines[nl - 1].text)) } else { (li, n) },
            Tecla::Izq | Tecla::Der | Tecla::Arr | Tecla::Aba => {}
            Tecla::Tab if m.mayus => return self.outline_promote().map(|_| true),
            Tecla::Tab => return self.outline_demote().map(|_| true),
            Tecla::Intro => return self.outline_enter().map(|_| true),
            Tecla::Borrar | Tecla::Supr => return self.outline_delete(k == Tecla::Borrar).map(|_| true),
            Tecla::Letra(_) if !m.ctrl && !m.alt => {
                let s: String = texto.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if s.is_empty() {
                    return Ok(false);
                }
                if !v.outline_writable(li) {
                    return Err("esta diapositiva no tiene sitio para este texto".into());
                }
                let o = &mut v.extra.outline;
                let b = byte(&o.lines[li].text, c);
                o.lines[li].text.insert_str(b, &s);
                o.cur.1 += chars(&s);
                v.outline_commit(ln.slide, true)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl VistaLaminas {
    /// Whether the line's slide has a placeholder for it.
    fn outline_writable(&self, li: usize) -> bool {
        let o = &self.extra.outline;
        let Some(l) = o.lines.get(li) else { return false };
        !if l.title { o.no_title.get(l.slide) } else { o.no_body.get(l.slide) }.copied().unwrap_or(true)
    }
}

impl App {
    fn outline_enter(&mut self) -> Result<(), String> {
        let v = self.outline_view().ok_or("")?;
        let o = &mut v.extra.outline;
        let (li, c) = o.cur;
        let ln = o.lines[li].clone();
        let b = byte(&ln.text, c);
        let resto = ln.text[b..].to_string();
        if ln.title {
            // A new slide after this one, with the rest of the title.
            o.lines[li].text.truncate(b);
            let s = ln.slide;
            let antes = v.outline_of(s);
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.cerrar_grupo();
            // One undo step.
            let k = e.agrupar(|e| {
                e.set_outline(s, &antes, false)?;
                let k = e.nueva_diapositiva(Some(s), NEW_LAYOUT)?;
                if !resto.is_empty() {
                    let mut x = e.outline(k);
                    x.title = x.title.map(|_| resto.clone());
                    e.set_outline(k, &x, false)?;
                }
                Ok(k)
            })?;
            v.outline_ready();
            let o = &mut v.extra.outline;
            o.cur = (o.lines.iter().position(|l| l.slide == k && l.title).unwrap_or(0), 0);
            return Ok(());
        }
        if !v.outline_writable(li) {
            return Ok(());
        }
        let o = &mut v.extra.outline;
        o.lines[li].text.truncate(b);
        o.lines.insert(li + 1, Line { text: resto, ..ln.clone() });
        o.cur = (li + 1, 0);
        v.outline_commit(ln.slide, false)
    }
    fn outline_delete(&mut self, back: bool) -> Result<(), String> {
        let v = self.outline_view().ok_or("")?;
        let o = &mut v.extra.outline;
        let (li, c) = o.cur;
        let ln = o.lines[li].clone();
        let n = chars(&ln.text);
        if !v.outline_writable(li) {
            return Ok(());
        }
        let o = &mut v.extra.outline;
        if back && c > 0 {
            let (a, b) = (byte(&ln.text, c - 1), byte(&ln.text, c));
            o.lines[li].text.replace_range(a..b, "");
            o.cur.1 -= 1;
            return v.outline_commit(ln.slide, true);
        }
        if !back && c < n {
            let (a, b) = (byte(&ln.text, c), byte(&ln.text, c + 1));
            o.lines[li].text.replace_range(a..b, "");
            return v.outline_commit(ln.slide, true);
        }
        // At a line's edge: it joins the one before (or the next one joins it), in the same slide.
        let (de, a) = if back { (li, li.wrapping_sub(1)) } else { (li + 1, li) };
        let (Some(x), Some(y)) = (o.lines.get(de).cloned(), o.lines.get(a).cloned()) else { return Ok(()) };
        if x.title || x.slide != y.slide {
            return Ok(());
        }
        let largo = chars(&y.text);
        o.lines[a].text.push_str(&x.text);
        o.lines.remove(de);
        o.cur = (a, largo);
        v.outline_commit(x.slide, false)
    }
    /// Tab: a paragraph one level deeper; a title becomes the last paragraph of the slide before.
    fn outline_demote(&mut self) -> Result<(), String> {
        let v = self.outline_view().ok_or("")?;
        let o = &mut v.extra.outline;
        let li = o.cur.0;
        let ln = o.lines[li].clone();
        if !ln.title {
            if ln.level < MAX_OUTLINE_LEVEL && v.outline_writable(li) {
                v.extra.outline.lines[li].level += 1;
                v.outline_commit(ln.slide, false)?;
            }
            return Ok(());
        }
        let s = ln.slide;
        let solo = !o.lines.iter().any(|l| l.slide == s && !l.title && !l.text.is_empty());
        if s == 0 || !solo || o.no_body.get(s - 1).copied().unwrap_or(true) {
            return Err("solo un título sin texto puede pasar a la diapositiva anterior".into());
        }
        let e = v.editor.as_mut().ok_or("no se puede editar")?;
        e.cerrar_grupo();
        let mut prev = e.outline(s - 1);
        let k = prev.body.as_ref().map_or(0, |b| b.len());
        prev.body.get_or_insert_with(Vec::new).push((0, ln.text.clone()));
        e.agrupar(|e| {
            e.set_outline(s - 1, &prev, false)?;
            e.borrar_diapositiva(s)
        })?;
        v.outline_ready();
        let o = &mut v.extra.outline;
        let t = o.lines.iter().position(|l| l.slide == s - 1 && l.title).unwrap_or(0);
        if ln.text.is_empty() && k == 0 {
            o.empty_line(s - 1, 0);
        }
        let i = (t + 1 + k).min(o.lines.len() - 1);
        o.cur = (i, o.cur.1.min(chars(&o.lines[i].text)));
        Ok(())
    }
    /// Shift+Tab: a paragraph one level up; one at the first level starts a new slide with it as
    /// its title, taking the paragraphs after it.
    fn outline_promote(&mut self) -> Result<(), String> {
        let v = self.outline_view().ok_or("")?;
        let li = v.extra.outline.cur.0;
        let ln = v.extra.outline.lines[li].clone();
        if ln.title || !v.outline_writable(li) {
            return Ok(());
        }
        let o = &mut v.extra.outline;
        if ln.level > 0 {
            v.extra.outline.lines[li].level -= 1;
            return v.outline_commit(ln.slide, false);
        }
        let s = ln.slide;
        let resto: Vec<(u8, String)> = o.lines[li + 1..].iter().take_while(|l| l.slide == s).map(|l| (l.level, l.text.clone())).collect();
        let e = v.editor.as_mut().ok_or("no se puede editar")?;
        e.cerrar_grupo();
        // Lines from `li` on were taken out of the slide above.
        let mut arriba = e.outline(s);
        if let Some(b) = arriba.body.as_mut() {
            let k = b.len().saturating_sub(resto.len() + 1);
            b.truncate(k);
        }
        let k = e.agrupar(|e| {
            e.set_outline(s, &arriba, false)?;
            let k = e.nueva_diapositiva(Some(s), NEW_LAYOUT)?;
            let mut x = e.outline(k);
            x.title = x.title.map(|_| ln.text.clone());
            if let Some(b) = x.body.as_mut() {
                *b = resto.clone();
            }
            e.set_outline(k, &x, false)?;
            Ok(k)
        })?;
        v.extra.outline.built.clear();
        v.outline_ready();
        let o = &mut v.extra.outline;
        o.cur = (o.lines.iter().position(|l| l.slide == k && l.title).unwrap_or(0), 0);
        Ok(())
    }
}

#[cfg(test)]
#[path = "outline_tests.rs"]
mod tests;
