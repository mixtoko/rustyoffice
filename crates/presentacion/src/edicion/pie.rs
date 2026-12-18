//! Header and footer: date, footer text and slide number on the slides, as PowerPoint writes
//! them (placeholders `dt`, `ftr` and `sldNum` that take their place from the layout).
use super::*;

/// Date on the slides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FechaPie {
    /// Today's date, updated whenever the presentation is shown.
    Auto,
    /// A fixed text.
    Fija(String),
}
/// What the footer of a slide shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pie {
    pub fecha: Option<FechaPie>,
    pub numero: bool,
    pub texto: Option<String>,
}

const TIPOS_PIE: [&str; 3] = ["dt", "ftr", "sldNum"];

/// Placeholder type of a shape of the tree, if it is one.
fn tipo_ph(f: &Elem) -> Option<String> {
    f.elems().find(|h| h.local().starts_with("nv"))?.hijo("nvPr")?.hijo("ph").map(|p| p.atr("type").unwrap_or_else(|| "obj".into()))
}

impl Editor {
    /// The footer of slide `i` as it is now.
    pub fn pie(&mut self, i: usize) -> Pie {
        let mut p = Pie::default();
        let Ok(x) = self.xml(i) else { return p };
        for f in arbol_de(&x.0.raiz).into_iter().flat_map(|t| t.elems()) {
            match tipo_ph(f).as_deref() {
                Some("sldNum") => p.numero = true,
                Some("ftr") => p.texto = Some(texto_de(f)),
                Some("dt") => {
                    let mut auto = false;
                    f.recorrer(&mut |e| auto |= e.es("fld") && e.atr("type").is_some_and(|t| t.starts_with("datetime")));
                    p.fecha = Some(if auto { FechaPie::Auto } else { FechaPie::Fija(texto_de(f)) });
                }
                _ => {}
            }
        }
        p
    }
    /// Whether slide `i` is a title slide (its layout is, or it has a centred title).
    pub fn es_portada(&mut self, i: usize) -> bool {
        let tiene = self.xml(i).is_ok_and(|x| arbol_de(&x.0.raiz).is_some_and(|t| t.elems().any(|f| tipo_ph(f).as_deref() == Some("ctrTitle"))));
        tiene || self.diseno_de(i).and_then(|k| self.disenos.get(k)).is_some_and(|d| d.marcadores.iter().any(|m| m.0 == "ctrTitle"))
    }
    /// Puts the footer on the slides listed (all in one undo step). With `sin_portada`, title
    /// slides get none.
    pub fn poner_pie(&mut self, diapos: &[usize], p: &Pie, sin_portada: bool) -> R<()> {
        if self.estado.gen > 0 {
            self.sincronizar();
        }
        let hoy = fecha_de_hoy();
        let n = self.num();
        let diapos: Vec<usize> = diapos.iter().copied().filter(|i| *i < n).collect();
        self.agrupar(|e| {
            for i in diapos {
                let pie = if sin_portada && e.es_portada(i) { Pie::default() } else { p.clone() };
                let idx = e.idx_pie(i);
                e.hacer(None, |e| {
                    let x = e.tocar(i)?;
                    let pp = x.0.raiz.prefijo().to_string();
                    let pa = prefijo(&mut x.0.raiz, A, "a");
                    let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
                    t.hijos.retain(|h| !matches!(h, Hijo::E(f) if tipo_ph(f).is_some_and(|t| TIPOS_PIE.contains(&t.as_str()))));
                    let mut n = siguiente_cnv(&x.0.raiz);
                    let mut nuevas = vec![];
                    let ph = |tipo: &str, nombre: &str, n: u32, cuerpo: String| {
                        let idx = idx.iter().find(|x| x.0 == tipo).and_then(|x| x.1.clone()).map_or(String::new(), |k| format!(" idx=\"{k}\""));
                        let tam = if tipo == "ftr" { "quarter" } else { "half" };
                        format!("<{pp}:sp><{pp}:nvSpPr><{pp}:cNvPr id=\"{n}\" name=\"{nombre} {n}\"/><{pp}:cNvSpPr><{pa}:spLocks noGrp=\"1\"/></{pp}:cNvSpPr><{pp}:nvPr><{pp}:ph type=\"{tipo}\" sz=\"{tam}\"{idx}/></{pp}:nvPr></{pp}:nvSpPr><{pp}:spPr/><{pp}:txBody><{pa}:bodyPr/><{pa}:lstStyle/><{pa}:p>{cuerpo}</{pa}:p></{pp}:txBody></{pp}:sp>")
                    };
                    let r = |s: &str| format!("<{pa}:r><{pa}:rPr lang=\"es-ES\"/><{pa}:t>{}</{pa}:t></{pa}:r>", ooxml::arbol::escapar(s));
                    if let Some(f) = &pie.fecha {
                        let c = match f {
                            FechaPie::Auto => format!("<{pa}:fld id=\"{{B6F15528-21DE-4FAA-801E-634DDDAF4B2C}}\" type=\"datetime1\"><{pa}:rPr lang=\"es-ES\"/><{pa}:t>{hoy}</{pa}:t></{pa}:fld>"),
                            FechaPie::Fija(s) => r(s),
                        };
                        nuevas.push(ph("dt", "Fecha", n, c));
                        n += 1;
                    }
                    if let Some(s) = pie.texto.as_deref().filter(|s| !s.is_empty()) {
                        nuevas.push(ph("ftr", "Pie de página", n, r(s)));
                        n += 1;
                    }
                    if pie.numero {
                        nuevas.push(ph("sldNum", "Número de diapositiva", n, format!("<{pa}:fld id=\"{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}\" type=\"slidenum\"><{pa}:rPr lang=\"es-ES\"/><{pa}:t>‹#›</{pa}:t></{pa}:fld>")));
                    }
                    for s in nuevas {
                        let f = x.0.de_texto(&s);
                        let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
                        let k = t.hijos.iter().position(|h| matches!(h, Hijo::E(f) if f.es("extLst"))).unwrap_or(t.hijos.len());
                        t.hijos.insert(k, Hijo::E(f));
                    }
                    Ok(())
                })?;
            }
            Ok(())
        })
    }
    /// `idx` of the date, footer and number placeholders of the slide's layout.
    fn idx_pie(&mut self, i: usize) -> Vec<(String, Option<String>)> {
        self.asegurar_patrones();
        let Some(parte) = self.diseno_de(i).and_then(|k| self.disenos.get(k)).map(|d| d.parte.clone()) else { return vec![] };
        let Some(k) = self.info_patrones.iter().position(|p| p.parte == parte) else { return vec![] };
        let Ok(x) = self.xml(PATRON + k) else { return vec![] };
        let mut v = vec![];
        for f in arbol_de(&x.0.raiz).into_iter().flat_map(|t| t.elems()) {
            let Some(p) = f.elems().find(|h| h.local().starts_with("nv")).and_then(|n| n.hijo("nvPr")?.hijo("ph")) else { continue };
            let t = p.atr("type").unwrap_or_default();
            if TIPOS_PIE.contains(&t.as_str()) {
                v.push((t, p.atr("idx")));
            }
        }
        v
    }
}

fn texto_de(f: &Elem) -> String {
    let mut s = String::new();
    f.recorrer(&mut |e| {
        if e.es("t") {
            s.push_str(&e.texto());
        }
    });
    s
}

/// Today as day/month/year, in local time if the system says so (UTC otherwise).
pub fn fecha_de_hoy() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (a, m, d) = civil(s.div_euclid(86_400));
    format!("{d}/{m}/{a}")
}
/// Year, month and day of a day count from 1970-01-01.
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
#[path = "pruebas_pie.rs"]
mod pruebas;
