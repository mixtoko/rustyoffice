//! Masters, layouts and themes edited like slides. Each one is a pseudo-slide from `MASTER` on,
//! so moving, resizing, typing, inserting and deleting work on them unchanged, and they share
//! the slides' undo. An edited one is put back in the package as soon as something is drawn, so
//! every slide that inherits from it shows the change; undoing it restores the original part.
use super::*;
use crate::look::FillLook;

/// Index of the first pseudo-slide: masters, layouts and themes.
pub const MASTER: usize = 1 << 24;
/// At most this many masters and layouts, so a damaged file cannot make the list endless.
const MAX_MASTERS: usize = 400;

/// What a pseudo-slide is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Master,
    Layout,
    Theme,
}
/// A master, layout or theme of the presentation.
#[derive(Clone, Debug)]
pub struct MasterInfo {
    pub part: String,
    pub name: String,
    pub class: Class,
    /// Position of its master in the list (its own, for a master).
    pub master: usize,
}

/// A slide or master background.
#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    /// The one of the layout or master underneath.
    Inherited,
    Color(u32),
    /// A gradient, a pattern or a colour.
    Fill(FillLook),
    /// Picture bytes and their extension (`png`, `jpg`...), stretched over the slide.
    Image(Vec<u8>, String),
}

/// The fill inside `e`, if all its colours are plain ones.
fn read_fill(e: &Elem) -> Option<FillLook> {
    let color = |e: &Elem| -> Option<(u32, f32)> {
        let c = e.child("srgbClr")?;
        // Any other change to the colour is not read here.
        if c.elems().any(|x| !x.is("alpha")) {
            return None;
        }
        let alpha = c.child("alpha").and_then(|a| a.attr("val")?.parse::<f32>().ok()).unwrap_or(100_000.) / 100_000.;
        Some((u32::from_str_radix(&c.attr("val")?, 16).ok()?, alpha))
    };
    if let Some(f) = e.child("solidFill") {
        return color(f).map(|c| FillLook::Solid(c.0));
    }
    if let Some(f) = e.child("pattFill") {
        return Some(FillLook::Pattern { prst: render::pattern::known(&f.attr("prst")?)?, front: color(f.child("fgClr")?)?.0, back: color(f.child("bgClr")?)?.0 });
    }
    let g = e.child("gradFill")?;
    let number = |e: &Elem, k: &str| e.attr(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.);
    let stops: Vec<render::figure::GradientStop> = g.child("gsLst")?.elems().map(|s| color(s).map(|(c, a)| (number(s, "pos").clamp(0., 100_000.) / 100_000., c, a))).collect::<Option<_>>()?;
    let mut look = crate::Gradient { angle: g.child("lin").map_or(0., |l| (number(l, "ang") / 60_000.).rem_euclid(360.)), ..crate::Gradient::two(0, 0) };
    if let Some(p) = g.child("path") {
        look.spread = if p.attr("path").as_deref() == Some("circle") { crate::Spread::Radial } else { crate::Spread::Rectangular };
        let r = p.child("fillToRect")?;
        let part = |k: &str| number(r, k).clamp(0., 100_000.) / 100_000.;
        look.focus = [part("l"), part("t"), 1. - part("r"), 1. - part("b")];
    }
    look.folded(&stops).map(FillLook::Gradient)
}
/// A built-in design: name, the twelve theme colours (dk1, lt1, dk2, lt2, accent1-6, hlink,
/// folHlink) and the heading and body fonts.
pub type Theme = (&'static str, [u32; 12], &'static str, &'static str);
pub const THEMES: [Theme; 8] = [
    ("Office", [0x000000, 0xFFFFFF, 0x44546A, 0xE7E6E6, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5, 0x70AD47, 0x0563C1, 0x954F72], "Calibri Light", "Calibri"),
    ("Azul", [0x000000, 0xFFFFFF, 0x17406D, 0xDBEFF9, 0x0F6FC6, 0x009DD9, 0x0BD0D9, 0x10CF9B, 0x7CCA62, 0xA5C249, 0x0563C1, 0x5B4F9B], "Calibri", "Calibri"),
    ("Verde", [0x000000, 0xFFFFFF, 0x455F51, 0xE3DED1, 0x549E39, 0x8AB833, 0xC0CF3A, 0x029676, 0x4AB5C4, 0x0989B1, 0x6B9F25, 0xBA6906], "Georgia", "Calibri"),
    ("Cálido", [0x000000, 0xFFFFFF, 0x4E3B30, 0xFBEEC9, 0xE84C22, 0xFFBD47, 0xB64926, 0xFF8427, 0xCC9900, 0xB22600, 0xCC9900, 0x666699], "Cambria", "Calibri"),
    ("Violeta", [0x000000, 0xFFFFFF, 0x373545, 0xDCD8DC, 0x8064A2, 0x4BACC6, 0xF79646, 0x9BBB59, 0xC0504D, 0x4F81BD, 0x7030A0, 0x954F72], "Calibri Light", "Calibri"),
    ("Mar", [0x000000, 0xFFFFFF, 0x1F2D3D, 0xD6E4EA, 0x1CADE4, 0x2683C6, 0x27CED7, 0x42BA97, 0x3E8853, 0x62A39F, 0x6B9F25, 0x9F6715], "Arial", "Arial"),
    ("Clásico", [0x000000, 0xFFFFFF, 0x1F497D, 0xEEECE1, 0x4F81BD, 0xC0504D, 0x9BBB59, 0x8064A2, 0x4BACC6, 0xF79646, 0x0000FF, 0x800080], "Cambria", "Cambria"),
    ("Grises", [0x000000, 0xFFFFFF, 0x000000, 0xF8F8F8, 0xDDDDDD, 0xB2B2B2, 0x969696, 0x808080, 0x5F5F5F, 0x4D4D4D, 0x5F5F5F, 0x919191], "Arial", "Arial"),
];
use ooxml::theme::COLOR_NAMES;
const CSLD_ORDER: &[&str] = &["bg", "spTree", "custDataLst", "controls", "extLst"];

impl Editor {
    /// Lists the masters, layouts and themes the first time they are needed.
    pub fn ensure_masters(&mut self) {
        if !self.parsed_masters {
            self.parsed_masters = true;
            self.read_masters();
        }
    }
    /// After undoing to a state from before the masters were listed: they come back unedited.
    pub(super) fn complete_masters(&mut self) {
        if self.state.masters.is_empty() && !self.master_info.is_empty() {
            let base = self.next_version;
            self.state.masters = self.master_info.iter().enumerate().map(|(k, i)| Arc::new(Slide { part: i.part.clone(), sid: u32::MAX - k as u32, rid: String::new(), x: None, notes: None, comments: None, equations: None, section: None, size: None, fresh: false, changed: false, show: base + k as u64 })).collect();
            self.next_version += self.master_info.len() as u64;
            self.state.infos = Arc::new(self.master_info.clone());
        }
    }
    /// Lists the masters with their layouts and themes, as pseudo-slides.
    fn read_masters(&mut self) {
        let mut v: Vec<MasterInfo> = vec![];
        let mut themes = vec![];
        for d in self.entries() {
            if v.len() >= MAX_MASTERS || v.iter().any(|i| key(&i.part) == key(&d.part)) {
                continue;
            }
            let (own, theme) = self.describe_master(&d.part, v.len(), &v);
            v.extend(own);
            themes.extend(theme.filter(|t| !themes.iter().any(|x: &MasterInfo| key(&x.part) == key(&t.part))));
        }
        v.extend(themes);
        self.design_parts = v.iter().map(|i| i.part.clone()).collect();
        self.next_master = v.len() as u32;
        self.master_info = v;
        self.state.masters.clear();
        self.complete_masters();
    }
    /// A master, its layouts and its theme, the first of them in place `k` of the list.
    pub(super) fn describe_master(&mut self, p: &str, k: usize, before: &[MasterInfo]) -> (Vec<MasterInfo>, Option<MasterInfo>) {
        let Ok(x) = self.q.xml(p) else { return (vec![], None) };
        let rp = self.q.relationships(p);
        let n_master = before.iter().filter(|i| i.class == Class::Master).count() + 1;
        let name = x.child("cSld").and_then(|c| c.attr("name")).filter(|n| !n.is_empty()).map_or_else(|| format!("{} {n_master}", tr("Patrón")), String::from);
        let mut v = vec![MasterInfo { part: p.to_string(), name, class: Class::Master, master: k }];
        for l in x.child("sldLayoutIdLst").into_iter().flat_map(|l| l.all_items("sldLayoutId")).filter_map(|l| rp.get(l.rel("id")?)).take(100) {
            if before.len() + v.len() >= MAX_MASTERS || l.external || !self.q.exists(&l.target) {
                continue;
            }
            let name = self.layouts.iter().find(|d| key(&d.part) == key(&l.target)).map_or_else(|| tr("Diseño").to_string(), |d| d.name.clone());
            v.push(MasterInfo { part: l.target.clone(), name, class: Class::Layout, master: k });
        }
        let theme = rp.values().find(|r| r.kind == "theme" && !r.external && self.q.exists(&r.target)).map(|t| MasterInfo { part: t.target.clone(), name: tr("Tema").into(), class: Class::Theme, master: k });
        (v, theme)
    }
    /// Masters, layouts and themes; pseudo-slide `MASTER + k` is entry `k`. Empty until
    /// [`Editor::ensure_masters`] (or [`Editor::master_of`]) lists them.
    pub fn masters(&self) -> &[MasterInfo] {
        &self.state.infos
    }
    /// The pseudo-slide of the layout a slide uses, or of the first master.
    pub fn master_of(&mut self, i: usize) -> Option<usize> {
        self.ensure_masters();
        let part = self.d(i)?.part.clone();
        let target = list_rels(&self.xml(i).ok()?.1, dir_of(&part)).into_values().find(|r| r.kind == "slideLayout").map(|r| r.target);
        let k = target.and_then(|d| self.state.infos.iter().position(|x| key(&x.part) == key(&d))).or_else(|| self.state.infos.iter().position(|x| x.class == Class::Master))?;
        Some(MASTER + k)
    }
    /// Puts edited masters, layouts and themes in the package and forgets what was drawn from
    /// them; those back as they were (after undoing) return to the original part.
    pub(super) fn synchronize(&mut self) {
        self.reader.total = self.num();
        if self.state.generation == 0 && self.sync_state.is_empty() {
            return;
        }
        // Those that another design took the place of are as they came, whatever was undone and redone.
        let gone: Vec<String> = self.sync_state.keys().filter(|p| !self.state.masters.iter().any(|d| d.part == **p)).cloned().collect();
        for p in gone {
            self.restore(&p);
            self.reader.forget(&p);
        }
        for k in 0..self.state.masters.len() {
            let d = self.state.masters[k].clone();
            let wants = d.x.as_ref().filter(|_| d.changed).map(|_| d.show);
            if self.sync_state.get(&d.part).copied() == wants {
                continue;
            }
            match (wants, d.x.as_deref()) {
                (Some(v), Some((a, r))) => {
                    // What was there first (a new presentation lives in `changes`), to go back to it.
                    if !self.previous.contains_key(&d.part) {
                        let p = [d.part.clone(), rels_path(&d.part)].map(|n| self.q.changes.get(&key(&n)).cloned());
                        self.previous.insert(d.part.clone(), p);
                    }
                    self.q.set(&d.part, a.write());
                    // A theme does not have to lead anywhere.
                    let rels = rels_path(&d.part);
                    if r.root.elems().next().is_some() || self.q.exists(&rels) {
                        self.q.set(&rels, r.write());
                    }
                    self.sync_state.insert(d.part.clone(), v);
                }
                _ => self.restore(&d.part),
            }
            self.reader.forget(&d.part);
        }
    }
    /// Puts back a master, layout or theme as it was before it was edited.
    pub(super) fn restore(&mut self, part: &str) {
        self.sync_state.remove(part);
        let Some(p) = self.previous.get(part).cloned() else { return };
        for (n, before) in [part.to_string(), rels_path(part)].into_iter().zip(p) {
            match before {
                Some(c) => self.q.changes.insert(key(&n), c),
                None => self.q.changes.remove(&key(&n)),
            };
        }
    }
    /// Background of a slide, layout or master. The text without a colour of its own is still read on it.
    pub fn set_background(&mut self, i: usize, f: Background) -> R<()> {
        self.ensure_masters();
        self.group(|e| {
            let before = e.colors_behind(i);
            e.put_background(i, f)?;
            e.keep_legible(i, &before)
        })
    }
    fn put_background(&mut self, i: usize, f: Background) -> R<()> {
        if i >= MASTER && self.state.infos.get(i - MASTER).is_none_or(|x| x.class == Class::Theme) {
            return Err("esto no tiene fondo".into());
        }
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        self.load(i)?;
        let media = match &f {
            Background::Image(b, ext) => {
                if render::image_size(b).is_none() {
                    return Err("ese archivo no es una imagen PNG, JPEG, GIF o BMP".into());
                }
                let ext = if ext == "jpeg" { "jpg" } else { ext.as_str() };
                let m = self.free_part("ppt/media", "fondo", ext);
                self.q.set(&m, b.clone());
                self.added.push((m.clone(), if ext == "jpg" { "image/jpeg".into() } else { format!("image/{ext}") }));
                Some(m)
            }
            _ => None,
        };
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            let pa = prefix(&mut x.0.root, A, "a");
            let rp = prefix(&mut x.0.root, RNS, "r");
            let fill = match &f {
                Background::Inherited => None,
                Background::Color(c) => Some(format!("<{pa}:solidFill>{}</{pa}:solidFill>", ooxml::theme::picked::dml(&format!("{pa}:"), *c, ""))),
                Background::Fill(FillLook::Nothing) => None,
                Background::Fill(f) => Some(paint::fill_xml(&pa, f, 0.)?),
                Background::Image(..) => {
                    let rid = add_rel(&mut x.1, dir_of(&part), "image", media.as_deref().unwrap_or_default(), false);
                    Some(format!("<{pa}:blipFill dpi=\"0\" rotWithShape=\"1\"><{pa}:blip {rp}:embed=\"{rid}\"/><{pa}:srcRect/><{pa}:stretch><{pa}:fillRect/></{pa}:stretch></{pa}:blipFill>"))
                }
            };
            let bg = fill.map(|r| x.0.from_text(&format!("<{pp}:bg><{pp}:bgPr>{r}<{pa}:effectLst/></{pp}:bgPr></{pp}:bg>")));
            let c = x.0.root.child_mut("cSld").ok_or("diapositiva dañada")?;
            c.remove("bg");
            if let Some(bg) = bg {
                insert(c, bg, CSLD_ORDER);
            }
            Ok(())
        })
    }
    /// What is behind a slide, whatever it is (a picture, a gradient, a colour of the theme), behind all of
    /// them: it goes to their masters, and no slide nor layout has one of its own. As one step.
    pub fn background_on_all(&mut self, i: usize) -> R<()> {
        let layout = self.master_of(i).ok_or("la presentación no tiene patrón")?;
        let whose = |e: &Self, k: usize| e.state.infos.get(k.wrapping_sub(MASTER)).map(|x| MASTER + x.master);
        let own = whose(self, layout).ok_or("la presentación no tiene patrón")?;
        let mut from = own;
        for k in [i, layout] {
            if self.has_background(k) {
                from = k;
                break;
            }
        }
        let mut masters: Vec<usize> = vec![own];
        for j in 0..self.num() {
            let of = self.master_of(j).and_then(|k| whose(self, k));
            masters.extend(of.filter(|m| !masters.contains(m)));
        }
        let layouts = (0..self.state.infos.len()).filter(|j| self.state.infos[*j].class == Class::Layout).map(|j| MASTER + j).filter(|j| whose(self, *j).is_some_and(|m| masters.contains(&m)));
        let covering: Vec<usize> = layouts.chain(0..self.num()).collect();
        self.group(|e| {
            for m in masters {
                if m != from {
                    let before = e.colors_behind(m);
                    e.copy_background(from, m)?;
                    e.keep_legible(m, &before)?;
                }
            }
            for k in covering {
                if e.has_background(k) {
                    e.set_background(k, Background::Inherited)?;
                }
            }
            Ok(())
        })
    }
    /// Gives `to` the background of `from`, with the pictures it has.
    fn copy_background(&mut self, from: usize, to: usize) -> R<()> {
        let rels = self.rels(from)?;
        let root = &self.xml(from)?.0.root;
        let Some(bg) = root.child("cSld").and_then(|c| c.child("bg")).cloned() else { return self.set_background(to, Background::Inherited) };
        let names: Vec<(String, String)> = root.list().into_iter().filter(|a| a.0.starts_with("xmlns")).map(|a| (a.0.to_string(), ooxml::xml::unescape(a.1.as_bytes()).into_owned())).collect();
        let prefix_rels = root.namespace(RNS).unwrap_or_default();
        self.load(to)?;
        let part = self.d(to).ok_or("no existe esa diapositiva")?.part.clone();
        self.make(None, |e| {
            let x = e.touch(to)?;
            let mut bg = x.0.copy(&bg);
            let prefixes = reference_prefixes(&bg, &prefix_rels);
            bg.walk_mut(&mut |k| {
                k.remove("extLst");
                for (n, v) in references(k, &prefixes) {
                    match rels.get(&v) {
                        Some(r) => k.set_attr(&n, &add_rel(&mut x.1, dir_of(&part), &r.kind, &r.target, r.external)),
                        None => k.remove_attr(&n),
                    }
                }
            });
            // Its names mean there what they meant here.
            for (n, uri) in &names {
                if x.0.root.list().into_iter().all(|a| a.0 != n || a.1 != uri) {
                    bg.set_attr(n, uri);
                }
            }
            let c = x.0.root.child_mut("cSld").ok_or("diapositiva dañada")?;
            c.remove("bg");
            insert(c, bg, CSLD_ORDER);
            Ok(())
        })
    }
    /// Whether a slide, layout or master has a background of its own.
    pub fn has_background(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| x.0.root.child("cSld").is_some_and(|c| c.child("bg").is_some()))
    }
    /// Own background colour of a slide, layout or master, if it is a plain colour.
    pub fn background_color(&mut self, i: usize) -> Option<u32> {
        let x = self.xml(i).ok()?;
        let s = x.0.root.child("cSld")?.child("bg")?.child("bgPr")?.child("solidFill")?.child("srgbClr")?.attr("val")?;
        u32::from_str_radix(&s, 16).ok()
    }
    /// What fills the own background of a slide, layout or master: `Nothing` without one, `Other`
    /// if it has colours of the theme or something that `Background::Fill` does not make.
    pub fn background_look(&mut self, i: usize) -> FillLook {
        let own = self.xml(i).ok().and_then(|x| x.0.root.child("cSld")?.child("bg").cloned());
        own.map_or(FillLook::Nothing, |b| b.child("bgPr").and_then(read_fill).unwrap_or(FillLook::Other))
    }
    /// Applies a built-in design (colours and fonts) to every theme of the presentation.
    pub fn set_theme(&mut self, k: usize) -> R<()> {
        let (name, colors, titles, text) = *THEMES.get(k).ok_or("no existe ese diseño")?;
        self.set_colors_and_fonts(name, colors, titles, text)
    }
    /// The colours and letters of the theme of the slide in view: heading and body.
    pub fn colors_and_fonts(&mut self, i: usize) -> Option<([u32; 12], String, String)> {
        let k = self.master_of(i)? - MASTER;
        let master = self.state.infos.get(k)?.master;
        let j = self.state.infos.iter().position(|x| x.class == Class::Theme && x.master == master).or_else(|| self.state.infos.iter().position(|x| x.class == Class::Theme))?;
        let x = self.xml(MASTER + j).ok()?;
        let el = x.0.root.child("themeElements")?;
        let cs = el.child("clrScheme")?;
        let color = |n: &str| {
            let c = cs.child(n)?.elems().next()?;
            let v = c.attr(if c.is("sysClr") { "lastClr" } else { "val" })?;
            u32::from_str_radix(&v, 16).ok().filter(|c| *c <= 0xFFFFFF)
        };
        let colors = std::array::from_fn(|k| color(COLOR_NAMES[k]).unwrap_or(THEMES[0].1[k]));
        let font = |n: &str| el.child("fontScheme").and_then(|f| f.child(n)?.child("latin")?.attr("typeface")).unwrap_or_else(|| "Calibri".into());
        Some((colors, font("majorFont"), font("minorFont")))
    }
    /// The twelve colours and the letters of the headings and the text, in every theme of the
    /// presentation.
    pub fn set_colors_and_fonts(&mut self, name: &str, colors: [u32; 12], titles: &str, text: &str) -> R<()> {
        self.ensure_masters();
        let themes: Vec<usize> = (0..self.state.infos.len()).filter(|j| self.state.infos[*j].class == Class::Theme).map(|j| MASTER + j).collect();
        if themes.is_empty() {
            return Err("la presentación no tiene tema".into());
        }
        self.make(None, |e| {
            for i in themes {
                let x = e.touch(i)?;
                let pa = x.0.root.namespace(A).unwrap_or_else(|| x.0.root.prefix().to_string());
                let n = |l: &str| if pa.is_empty() { l.to_string() } else { format!("{pa}:{l}") };
                let children: Vec<Elem> = COLOR_NAMES.iter().zip(colors).map(|(k, c)| x.0.from_text(&format!("<{}><{} val=\"{:06X}\"/></{}>", n(k), n("srgbClr"), c, n(k)))).collect();
                let font = |a: &mut Tree, f: &str| a.from_text(&format!("<{} typeface=\"{}\"/>", n("latin"), ooxml::tree::escape(f)));
                let (lat_t, lat_x) = (font(&mut x.0, titles), font(&mut x.0, text));
                let el = x.0.root.child_mut("themeElements").ok_or("el tema está dañado")?;
                let cs = el.child_mut("clrScheme").ok_or("el tema está dañado")?;
                cs.set_attr("name", name);
                // Extra children (extLst) go after the colours.
                cs.children.retain(|h| matches!(h, Child::E(c) if !COLOR_NAMES.contains(&c.local())));
                for (j, h) in children.into_iter().enumerate() {
                    cs.children.insert(j, Child::E(h));
                }
                if let Some(fs) = el.child_mut("fontScheme") {
                    fs.set_attr("name", name);
                    for (k, l) in [("majorFont", lat_t), ("minorFont", lat_x)] {
                        if let Some(m) = fs.child_mut(k) {
                            m.remove("latin");
                            m.children.insert(0, Child::E(l));
                        }
                    }
                }
            }
            Ok(())
        })
    }
}

fn tr(s: &'static str) -> &'static str {
    crate::TRANSLATE.get().map_or(s, |t| t(s))
}

#[cfg(test)]
#[path = "master_tests.rs"]
mod tests;
