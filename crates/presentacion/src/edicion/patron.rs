//! Masters, layouts and themes edited like slides. Each one is a pseudo-slide from `PATRON` on,
//! so moving, resizing, typing, inserting and deleting work on them unchanged, and they share
//! the slides' undo. An edited one is put back in the package as soon as something is drawn, so
//! every slide that inherits from it shows the change; undoing it restores the original part.
use super::*;

/// Index of the first pseudo-slide: masters, layouts and themes.
pub const PATRON: usize = 1 << 24;
/// At most this many masters and layouts, so a damaged file cannot make the list endless.
const MAX_PATRONES: usize = 400;

/// What a pseudo-slide is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Patron,
    Diseno,
    Tema,
}
/// A master, layout or theme of the presentation.
#[derive(Clone, Debug)]
pub struct InfoPatron {
    pub parte: String,
    pub nombre: String,
    pub clase: Clase,
    /// Position of its master in the list (its own, for a master).
    pub patron: usize,
}

/// A slide or master background.
#[derive(Clone, Debug, PartialEq)]
pub enum Fondo {
    /// The one of the layout or master underneath.
    Heredado,
    Color(u32),
    /// Picture bytes and their extension (`png`, `jpg`...), stretched over the slide.
    Imagen(Vec<u8>, String),
}

/// A built-in design: name, the twelve theme colours (dk1, lt1, dk2, lt2, accent1-6, hlink,
/// folHlink) and the heading and body fonts.
pub type Tema = (&'static str, [u32; 12], &'static str, &'static str);
pub const TEMAS: [Tema; 8] = [
    ("Office", [0x000000, 0xFFFFFF, 0x44546A, 0xE7E6E6, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5, 0x70AD47, 0x0563C1, 0x954F72], "Calibri Light", "Calibri"),
    ("Azul", [0x000000, 0xFFFFFF, 0x17406D, 0xDBEFF9, 0x0F6FC6, 0x009DD9, 0x0BD0D9, 0x10CF9B, 0x7CCA62, 0xA5C249, 0x0563C1, 0x5B4F9B], "Calibri", "Calibri"),
    ("Verde", [0x000000, 0xFFFFFF, 0x455F51, 0xE3DED1, 0x549E39, 0x8AB833, 0xC0CF3A, 0x029676, 0x4AB5C4, 0x0989B1, 0x6B9F25, 0xBA6906], "Georgia", "Calibri"),
    ("Cálido", [0x000000, 0xFFFFFF, 0x4E3B30, 0xFBEEC9, 0xE84C22, 0xFFBD47, 0xB64926, 0xFF8427, 0xCC9900, 0xB22600, 0xCC9900, 0x666699], "Cambria", "Calibri"),
    ("Violeta", [0x000000, 0xFFFFFF, 0x373545, 0xDCD8DC, 0x8064A2, 0x4BACC6, 0xF79646, 0x9BBB59, 0xC0504D, 0x4F81BD, 0x7030A0, 0x954F72], "Calibri Light", "Calibri"),
    ("Mar", [0x000000, 0xFFFFFF, 0x1F2D3D, 0xD6E4EA, 0x1CADE4, 0x2683C6, 0x27CED7, 0x42BA97, 0x3E8853, 0x62A39F, 0x6B9F25, 0x9F6715], "Arial", "Arial"),
    ("Clásico", [0x000000, 0xFFFFFF, 0x1F497D, 0xEEECE1, 0x4F81BD, 0xC0504D, 0x9BBB59, 0x8064A2, 0x4BACC6, 0xF79646, 0x0000FF, 0x800080], "Cambria", "Cambria"),
    ("Grises", [0x000000, 0xFFFFFF, 0x000000, 0xF8F8F8, 0xDDDDDD, 0xB2B2B2, 0x969696, 0x808080, 0x5F5F5F, 0x4D4D4D, 0x5F5F5F, 0x919191], "Arial", "Arial"),
];
const NOMBRES_COLOR: [&str; 12] = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
const ORDEN_CSLD: &[&str] = &["bg", "spTree", "custDataLst", "controls", "extLst"];

impl Editor {
    /// Lists the masters, layouts and themes the first time they are needed.
    pub fn asegurar_patrones(&mut self) {
        if !self.patrones_leidos {
            self.patrones_leidos = true;
            self.leer_patrones();
        }
    }
    /// After undoing to a state from before the masters were listed: they come back unedited.
    pub(super) fn completar_patrones(&mut self) {
        if self.estado.patrones.is_empty() && !self.info_patrones.is_empty() {
            let base = self.sig_ver;
            self.estado.patrones = self.info_patrones.iter().enumerate().map(|(k, i)| Arc::new(Diapo { parte: i.parte.clone(), sid: u32::MAX - k as u32, rid: String::new(), x: None, notas: None, nueva: false, cambiada: false, ver: base + k as u64 })).collect();
            self.sig_ver += self.info_patrones.len() as u64;
        }
    }
    /// Lists the masters with their layouts and themes, as pseudo-slides.
    fn leer_patrones(&mut self) {
        let rels = lista_rels(&self.pres_rels, dir_de(&self.pres_parte));
        let ids: Vec<String> = self.pres.raiz.hijo("sldMasterIdLst").into_iter().flat_map(|l| l.elems()).filter_map(|m| m.atr("r:id")).collect();
        let mut v: Vec<InfoPatron> = vec![];
        let mut temas = vec![];
        for p in ids.iter().filter_map(|i| rels.get(i)).map(|r| r.destino.clone()) {
            let Ok(x) = self.q.xml(&p) else { continue };
            if v.len() >= MAX_PATRONES || v.iter().any(|i| clave(&i.parte) == clave(&p)) {
                continue;
            }
            let rp = self.q.relaciones(&p);
            let k = v.len();
            let n_patron = v.iter().filter(|i| i.clase == Clase::Patron).count() + 1;
            let nombre = x.hijo("cSld").and_then(|c| c.atr("name")).filter(|n| !n.is_empty()).map_or_else(|| format!("{} {n_patron}", tr("Patrón")), String::from);
            v.push(InfoPatron { parte: p.clone(), nombre, clase: Clase::Patron, patron: k });
            for l in x.hijo("sldLayoutIdLst").into_iter().flat_map(|l| l.todos("sldLayoutId")).filter_map(|l| rp.get(l.rel("id")?)).take(100) {
                if v.len() >= MAX_PATRONES || l.externa || !self.q.existe(&l.destino) {
                    continue;
                }
                let nombre = self.disenos.iter().find(|d| clave(&d.parte) == clave(&l.destino)).map_or_else(|| tr("Diseño").to_string(), |d| d.nombre.clone());
                v.push(InfoPatron { parte: l.destino.clone(), nombre, clase: Clase::Diseno, patron: k });
            }
            if let Some(t) = rp.values().find(|r| r.tipo == "theme" && !r.externa && self.q.existe(&r.destino)) {
                if !temas.iter().any(|x: &InfoPatron| clave(&x.parte) == clave(&t.destino)) {
                    temas.push(InfoPatron { parte: t.destino.clone(), nombre: tr("Tema").into(), clase: Clase::Tema, patron: k });
                }
            }
        }
        v.extend(temas);
        let mut diapos = vec![];
        for (k, i) in v.iter().enumerate() {
            diapos.push(Arc::new(Diapo { parte: i.parte.clone(), sid: u32::MAX - k as u32, rid: String::new(), x: None, notas: None, nueva: false, cambiada: false, ver: self.sig_ver }));
            self.sig_ver += 1;
        }
        self.info_patrones = v;
        self.estado.patrones = diapos;
    }
    /// Masters, layouts and themes; pseudo-slide `PATRON + k` is entry `k`. Empty until
    /// [`Editor::asegurar_patrones`] (or [`Editor::patron_de`]) lists them.
    pub fn patrones(&self) -> &[InfoPatron] {
        &self.info_patrones
    }
    /// The pseudo-slide of the layout a slide uses, or of the first master.
    pub fn patron_de(&mut self, i: usize) -> Option<usize> {
        self.asegurar_patrones();
        let parte = self.d(i)?.parte.clone();
        let destino = lista_rels(&self.xml(i).ok()?.1, dir_de(&parte)).into_values().find(|r| r.tipo == "slideLayout").map(|r| r.destino);
        let k = destino.and_then(|d| self.info_patrones.iter().position(|x| clave(&x.parte) == clave(&d))).or_else(|| self.info_patrones.iter().position(|x| x.clase == Clase::Patron))?;
        Some(PATRON + k)
    }
    /// Puts edited masters, layouts and themes in the package and forgets what was drawn from
    /// them; those back as they were (after undoing) return to the original part.
    pub(super) fn sincronizar(&mut self) {
        if self.estado.gen == 0 && self.sincro.is_empty() {
            return;
        }
        for k in 0..self.estado.patrones.len() {
            let d = self.estado.patrones[k].clone();
            let quiere = d.x.as_ref().filter(|_| d.cambiada).map(|_| d.ver);
            if self.sincro.get(&d.parte).copied() == quiere {
                continue;
            }
            match (quiere, d.x.as_deref()) {
                (Some(v), Some((a, r))) => {
                    // What was there first (a new presentation lives in `cambios`), to go back to it.
                    if !self.previos.contains_key(&d.parte) {
                        let p = [d.parte.clone(), rels_de(&d.parte)].map(|n| self.q.cambios.get(&clave(&n)).cloned());
                        self.previos.insert(d.parte.clone(), p);
                    }
                    self.q.poner(&d.parte, a.escribir());
                    self.q.poner(&rels_de(&d.parte), r.escribir());
                    self.sincro.insert(d.parte.clone(), v);
                }
                _ => self.restaurar(&d.parte),
            }
            self.lector.olvidar(&d.parte);
        }
    }
    /// Puts back a master, layout or theme as it was before it was edited.
    pub(super) fn restaurar(&mut self, parte: &str) {
        self.sincro.remove(parte);
        let Some(p) = self.previos.get(parte).cloned() else { return };
        for (n, antes) in [parte.to_string(), rels_de(parte)].into_iter().zip(p) {
            match antes {
                Some(c) => self.q.cambios.insert(clave(&n), c),
                None => self.q.cambios.remove(&clave(&n)),
            };
        }
    }
    /// Background of a slide, layout or master.
    pub fn poner_fondo(&mut self, i: usize, f: Fondo) -> R<()> {
        self.asegurar_patrones();
        if i >= PATRON && self.info_patrones.get(i - PATRON).is_none_or(|x| x.clase == Clase::Tema) {
            return Err("esto no tiene fondo".into());
        }
        let parte = self.d(i).ok_or("no existe esa diapositiva")?.parte.clone();
        self.cargar(i)?;
        let media = match &f {
            Fondo::Imagen(b, ext) => {
                if dibujo::medir_imagen(b).is_none() {
                    return Err("ese archivo no es una imagen PNG, JPEG, GIF o BMP".into());
                }
                let ext = if ext == "jpeg" { "jpg" } else { ext.as_str() };
                let m = self.parte_libre("ppt/media", "fondo", ext);
                self.q.poner(&m, b.clone());
                self.anadidas.push((m.clone(), if ext == "jpg" { "image/jpeg".into() } else { format!("image/{ext}") }));
                Some(m)
            }
            _ => None,
        };
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pp = x.0.raiz.prefijo().to_string();
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let rp = prefijo(&mut x.0.raiz, RNS, "r");
            let relleno = match &f {
                Fondo::Heredado => None,
                Fondo::Color(c) => Some(format!("<{pa}:solidFill><{pa}:srgbClr val=\"{:06X}\"/></{pa}:solidFill>", c & 0xFFFFFF)),
                Fondo::Imagen(..) => {
                    let rid = anadir_rel(&mut x.1, dir_de(&parte), "image", media.as_deref().unwrap_or_default(), false);
                    Some(format!("<{pa}:blipFill dpi=\"0\" rotWithShape=\"1\"><{pa}:blip {rp}:embed=\"{rid}\"/><{pa}:srcRect/><{pa}:stretch><{pa}:fillRect/></{pa}:stretch></{pa}:blipFill>"))
                }
            };
            let bg = relleno.map(|r| x.0.de_texto(&format!("<{pp}:bg><{pp}:bgPr>{r}<{pa}:effectLst/></{pp}:bgPr></{pp}:bg>")));
            let c = x.0.raiz.hijo_mut("cSld").ok_or("diapositiva dañada")?;
            c.quitar("bg");
            if let Some(bg) = bg {
                insertar(c, bg, ORDEN_CSLD);
            }
            Ok(())
        })
    }
    /// Whether a slide, layout or master has a background of its own.
    pub fn tiene_fondo(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| x.0.raiz.hijo("cSld").is_some_and(|c| c.hijo("bg").is_some()))
    }
    /// Own background colour of a slide, layout or master, if it is a plain colour.
    pub fn color_fondo(&mut self, i: usize) -> Option<u32> {
        let x = self.xml(i).ok()?;
        let s = x.0.raiz.hijo("cSld")?.hijo("bg")?.hijo("bgPr")?.hijo("solidFill")?.hijo("srgbClr")?.atr("val")?;
        u32::from_str_radix(&s, 16).ok()
    }
    /// Applies a built-in design (colours and fonts) to every theme of the presentation.
    pub fn poner_tema(&mut self, k: usize) -> R<()> {
        self.asegurar_patrones();
        let (nombre, colores, titulos, texto) = *TEMAS.get(k).ok_or("no existe ese diseño")?;
        let temas: Vec<usize> = (0..self.info_patrones.len()).filter(|j| self.info_patrones[*j].clase == Clase::Tema).map(|j| PATRON + j).collect();
        if temas.is_empty() {
            return Err("la presentación no tiene tema".into());
        }
        self.hacer(None, |e| {
            for i in temas {
                let x = e.tocar(i)?;
                let pa = x.0.raiz.nombre_espacio(A).unwrap_or_else(|| x.0.raiz.prefijo().to_string());
                let n = |l: &str| if pa.is_empty() { l.to_string() } else { format!("{pa}:{l}") };
                let hijos: Vec<Elem> = NOMBRES_COLOR.iter().zip(colores).map(|(k, c)| x.0.de_texto(&format!("<{}><{} val=\"{:06X}\"/></{}>", n(k), n("srgbClr"), c, n(k)))).collect();
                let fuente = |a: &mut Arbol, f: &str| a.de_texto(&format!("<{} typeface=\"{}\"/>", n("latin"), ooxml::arbol::escapar(f)));
                let (lat_t, lat_x) = (fuente(&mut x.0, titulos), fuente(&mut x.0, texto));
                let el = x.0.raiz.hijo_mut("themeElements").ok_or("el tema está dañado")?;
                let cs = el.hijo_mut("clrScheme").ok_or("el tema está dañado")?;
                cs.poner_atr("name", nombre);
                // Extra children (extLst) go after the colours.
                cs.hijos.retain(|h| matches!(h, Hijo::E(c) if !NOMBRES_COLOR.contains(&c.local())));
                for (j, h) in hijos.into_iter().enumerate() {
                    cs.hijos.insert(j, Hijo::E(h));
                }
                if let Some(fs) = el.hijo_mut("fontScheme") {
                    fs.poner_atr("name", nombre);
                    for (k, l) in [("majorFont", lat_t), ("minorFont", lat_x)] {
                        if let Some(m) = fs.hijo_mut(k) {
                            m.quitar("latin");
                            m.hijos.insert(0, Hijo::E(l));
                        }
                    }
                }
            }
            Ok(())
        })
    }
}

fn tr(s: &'static str) -> &'static str {
    crate::TRADUCIR.get().map_or(s, |t| t(s))
}

#[cfg(test)]
#[path = "pruebas_patron.rs"]
mod pruebas;
