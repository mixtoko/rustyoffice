//! Slide show settings: loop until Esc, where the show starts, whether slides go on by their
//! timings, and custom shows (named lists of slides). They live in `presProps.xml` (`p:showPr`)
//! and `presentation.xml` (`p:custShowLst`); slides are kept by their `sldId`, so moving or
//! deleting slides keeps the lists right, and a deleted slide leaves the lists it was in.
use super::*;
use std::fmt::Write;

/// At most this many custom shows, and slides in each.
const MAX_SHOWS: usize = 200;

/// Which slides a show presents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowRange {
    #[default]
    All,
    /// From this slide (from 0) to the end.
    From(usize),
    /// The custom show at this position.
    Custom(usize),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomShow {
    pub name: String,
    /// Slides (from 0), in the order they are shown.
    pub slides: Vec<usize>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShowSettings {
    /// Starts again after the last slide, until Esc.
    pub looping: bool,
    /// Slides go on by themselves after their time, if they have one.
    pub use_timings: bool,
    pub range: ShowRange,
    pub custom: Vec<CustomShow>,
}
impl Default for ShowSettings {
    fn default() -> Self {
        ShowSettings { looping: false, use_timings: true, range: ShowRange::All, custom: vec![] }
    }
}

/// As kept in the editor's state: slides by `sldId`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Stored {
    looping: bool,
    use_timings: bool,
    from: Option<u32>,
    current: Option<usize>,
    custom: Vec<(String, Vec<u32>)>,
}

impl Editor {
    fn sid_of_rid(&self, rid: &str) -> Option<u32> {
        self.estado.diapos.iter().find(|d| d.rid == rid).map(|d| d.sid)
    }
    /// The presentation's properties part, if it has one.
    fn props_part(&self) -> Option<String> {
        lista_rels(&self.pres_rels, dir_de(&self.pres_parte)).into_values().find(|r| r.tipo == "presProps").map(|r| r.destino)
    }
    /// The settings as the file has them.
    fn stored_from_file(&mut self) -> Stored {
        let rp = self.pres.raiz.nombre_espacio(RNS).unwrap_or("r".into());
        let mut s = Stored { use_timings: true, ..Default::default() };
        let mut ids = vec![];
        for c in self.pres.raiz.hijo("custShowLst").into_iter().flat_map(|l| l.elems()).filter(|e| e.es("custShow")).take(MAX_SHOWS) {
            let slides = c.hijo("sldLst").into_iter().flat_map(|l| l.elems()).filter_map(|x| x.atr(&format!("{rp}:id"))).filter_map(|r| self.sid_of_rid(&r)).take(MAX_DIAPOS).collect();
            s.custom.push((c.atr("name").unwrap_or_default(), slides));
            ids.push(c.atr("id"));
        }
        let Some(x) = self.props_part().and_then(|p| self.q.xml(&p).ok()) else { return s };
        let Some(pr) = x.hijo("showPr") else { return s };
        s.looping = matches!(pr.atr("loop"), Some("1" | "true"));
        s.use_timings = !matches!(pr.atr("useTimings"), Some("0" | "false"));
        if let Some(r) = pr.hijo("sldRg") {
            s.from = r.num::<usize>("st").filter(|n| *n > 1).and_then(|n| self.estado.diapos.get(n - 1)).map(|d| d.sid);
        }
        if let Some(c) = pr.hijo("custShow").and_then(|c| c.atr("id")) {
            s.current = ids.iter().position(|i| i.as_deref() == Some(c));
        }
        s
    }
    fn stored(&mut self) -> Stored {
        match &self.estado.show {
            Some(s) => (**s).clone(),
            // Read once: saving rewrites the package, and undoing must go back to the original.
            None => match &self.show_file {
                Some(s) => s.clone(),
                None => {
                    let s = self.stored_from_file();
                    self.show_file = Some(s.clone());
                    s
                }
            },
        }
    }
    pub fn show_settings(&mut self) -> ShowSettings {
        let s = self.stored();
        let pos = |sid: &u32| self.estado.diapos.iter().position(|d| d.sid == *sid);
        let custom: Vec<CustomShow> = s.custom.iter().map(|(n, v)| CustomShow { name: n.clone(), slides: v.iter().filter_map(pos).collect() }).collect();
        let range = match (s.current.filter(|c| *c < custom.len()), s.from.and_then(|f| pos(&f))) {
            (Some(c), _) => ShowRange::Custom(c),
            (None, Some(k)) if k > 0 => ShowRange::From(k),
            _ => ShowRange::All,
        };
        ShowSettings { looping: s.looping, use_timings: s.use_timings, range, custom }
    }
    pub fn set_show_settings(&mut self, x: &ShowSettings) -> R<()> {
        let sid = |k: &usize| self.estado.diapos.get(*k).map(|d| d.sid);
        let custom: Vec<(String, Vec<u32>)> = x.custom.iter().take(MAX_SHOWS).map(|c| (c.name.trim().to_string(), c.slides.iter().filter_map(sid).collect())).collect();
        if custom.iter().any(|c| c.0.is_empty()) {
            return Err("cada presentación personalizada necesita un nombre".into());
        }
        let (from, current) = match x.range {
            ShowRange::All => (None, None),
            ShowRange::From(k) => (sid(&k).filter(|_| k > 0), None),
            ShowRange::Custom(c) => (None, Some(c).filter(|c| *c < custom.len())),
        };
        let s = Stored { looping: x.looping, use_timings: x.use_timings, from, current, custom };
        if s == self.stored() {
            return Ok(());
        }
        self.hacer(None, |ed| {
            ed.estado.show = Some(Arc::new(s));
            Ok(())
        })
    }
    /// On saving: the custom shows only name slides that are still there, and changed settings
    /// are written. `pres` and `pres_rels` are the copies being written.
    pub(super) fn write_show(&mut self, pres: &mut Arbol, pres_rels: &mut Arbol, nuevas_ct: &mut Vec<(String, String)>, escritas: &mut Vec<String>) -> R<()> {
        let pp = pres.raiz.prefijo().to_string();
        let rp = pres.raiz.nombre_espacio(RNS).unwrap_or_else(|| prefijo(&mut pres.raiz, RNS, "r"));
        let Some(s) = self.estado.show.clone() else {
            // Unchanged: only references to deleted slides go, or PowerPoint repairs the file.
            let vivas: HashSet<String> = self.estado.diapos.iter().map(|d| d.rid.clone()).collect();
            let attr = format!("{rp}:id");
            if let Some(l) = pres.raiz.hijo_mut("custShowLst") {
                for c in l.elems_mut() {
                    if let Some(sl) = c.hijo_mut("sldLst") {
                        sl.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.atr(&attr).is_some_and(|r| !vivas.contains(&r))));
                    }
                }
            }
            return Ok(());
        };
        // The custom shows, written again.
        pres.raiz.quitar("custShowLst");
        if !s.custom.is_empty() {
            let mut x = format!("<{pp}:custShowLst>");
            for (k, (n, v)) in s.custom.iter().enumerate() {
                let _ = write!(x, "<{pp}:custShow name=\"{}\" id=\"{k}\"><{pp}:sldLst>", ooxml::arbol::escapar(n));
                for d in v.iter().filter_map(|sid| self.estado.diapos.iter().find(|d| d.sid == *sid)) {
                    let _ = write!(x, "<{pp}:sld {rp}:id=\"{}\"/>", d.rid);
                }
                let _ = write!(x, "</{pp}:sldLst></{pp}:custShow>");
            }
            x += &format!("</{pp}:custShowLst>");
            let e = pres.de_texto(&x);
            insertar(&mut pres.raiz, e, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
        }
        // `p:showPr` in the presentation's properties.
        let parte = match self.props_part() {
            Some(p) => p,
            None => {
                let p = self.parte_libre("ppt", "presProps", "xml");
                anadir_rel(pres_rels, dir_de(&self.pres_parte), "presProps", &p, false);
                nuevas_ct.push((p.clone(), "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml".into()));
                p
            }
        };
        let mut a = match self.q.parte(&parte).ok().and_then(|b| Arbol::leer(&b).ok()) {
            Some(a) => a,
            None => Arbol::leer(format!("<p:presentationPr {NS}/>").as_bytes()).map_err(err)?,
        };
        let p = a.raiz.prefijo().to_string();
        let mut pr = a.raiz.hijo("showPr").cloned().unwrap_or_else(|| a.nuevo(&format!("{p}:showPr")));
        a.raiz.quitar("showPr");
        match s.looping {
            true => pr.poner_atr("loop", "1"),
            false => pr.quitar_atr("loop"),
        }
        match s.use_timings {
            true => pr.quitar_atr("useTimings"),
            false => pr.poner_atr("useTimings", "0"),
        }
        pr.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("sldAll") || e.es("sldRg") || e.es("custShow")));
        let pos = |sid: u32| self.estado.diapos.iter().position(|d| d.sid == sid);
        let rango = match (s.current, s.from.and_then(pos)) {
            (Some(c), _) => format!("<{p}:custShow id=\"{c}\"/>"),
            (None, Some(k)) => format!("<{p}:sldRg st=\"{}\" end=\"{}\"/>", k + 1, self.num().max(k + 1)),
            _ => format!("<{p}:sldAll/>"),
        };
        let r = a.de_texto(&rango);
        insertar(&mut pr, r, &["present", "browse", "kiosk", "sldAll", "sldRg", "custShow", "penClr", "extLst"]);
        insertar(&mut a.raiz, pr, &["htmlPubPr", "webPr", "prnPr", "showPr", "clrMru", "extLst"]);
        pon(&mut self.q, escritas, &parte, a.escribir());
        Ok(())
    }
}

#[cfg(test)]
mod tests;
