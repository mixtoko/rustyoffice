use crate::estilos::Estilos;
use crate::*;
use ooxml::xml::{Ev, Lector, Nodo};
use ooxml::{Paquete, Relaciones};
use std::path::Path;

const EMU: f64 = 9525.;
const MAX_TEXTOS: usize = u32::MAX as usize;

fn rango_grande() -> Error {
    Error::Grande
}

/// Undoes Excel's `_x000D_` escapes.
fn escapes(s: &mut String) {
    if !s.contains("_x") {
        return;
    }
    let mut o = String::with_capacity(s.len());
    let mut r = s.as_str();
    while let Some(i) = r.find("_x") {
        o.push_str(&r[..i]);
        let h = r.get(i + 2..i + 6).filter(|_| r.as_bytes().get(i + 6) == Some(&b'_'));
        match h.and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
            Some(c) => {
                if c != '\r' {
                    o.push(c);
                }
                r = &r[i + 7..];
            }
            None => {
                o.push_str("_x");
                r = &r[i + 2..];
            }
        }
    }
    o.push_str(r);
    *s = o;
}

/// Text of `si` or `is`, with its runs if it has its own formatting. Ignores the phonetic guide.
fn leer_si<R: std::io::Read>(l: &mut Lector<R>, e: &Estilos) -> Result<(String, Vec<Tramo>), Error> {
    let (mut t, mut v) = (String::new(), vec![]);
    let mut fuente = None;
    loop {
        match l.sig()? {
            Ev::Abre => match l.nombre() {
                b"t" => {
                    let x = l.texto_hasta_cierre()?;
                    if let Some(f) = fuente.take() {
                        v.push(Tramo { ini: t.len(), fuente: f });
                    }
                    t.push_str(&x);
                }
                b"r" => {
                    let n = l.nodo()?;
                    let f = n.hijo("rPr").map(|r| e.leer_fuente(r));
                    if f.is_some() || !v.is_empty() {
                        // Without its own formatting the cell's one is used: marked with size 0.
                        let f = f.unwrap_or(Fuente { tam: 0., ..Default::default() });
                        if v.is_empty() && !t.is_empty() {
                            v.push(Tramo { ini: 0, fuente: Fuente { tam: 0., ..Default::default() } });
                        }
                        v.push(Tramo { ini: t.len(), fuente: f });
                    }
                    if let Some(x) = n.hijo("t") {
                        t.push_str(&x.texto);
                    }
                }
                _ => {
                    l.texto_hasta_cierre()?;
                }
            },
            Ev::Cierra => break,
            Ev::Fin => return Err(Error::Danado("textos incompletos".into())),
            Ev::Texto => {}
        }
    }
    if v.is_empty() {
        escapes(&mut t);
    }
    Ok((t, v))
}

fn leer_textos(p: &mut Paquete, parte: &str, e: &Estilos) -> Result<Textos, Error> {
    p.con_parte(parte, |r| {
        let mut l = Lector::nuevo(r)?;
        let mut t = Textos::default();
        loop {
            match l.sig()? {
                Ev::Abre if l.nombre() == b"si" => {
                    let (s, v) = leer_si(&mut l, e)?;
                    if t.arena.len() + s.len() > MAX_TEXTOS {
                        return Err(rango_grande());
                    }
                    t.arena.push_str(&s);
                    if !v.is_empty() {
                        t.ricos.insert(t.fin.len() as u32, v);
                    }
                    t.fin.push(t.arena.len() as u32);
                }
                Ev::Fin => break,
                _ => {}
            }
        }
        t.arena.shrink_to_fit();
        t.fin.shrink_to_fit();
        Ok(t)
    })
}

fn num(b: &[u8]) -> Option<f64> {
    let b = b.trim_ascii();
    if !b.is_empty() && b.len() <= 15 && b.iter().all(|c| c.is_ascii_digit()) {
        return Some(b.iter().fold(0u64, |a, c| a * 10 + (c - b'0') as u64) as f64);
    }
    std::str::from_utf8(b).ok()?.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn fecha_iso(t: &str, f1904: bool) -> Option<f64> {
    let (d, h) = t.split_once('T').unwrap_or((t, ""));
    let mut p = d.split('-').map(|x| x.parse::<i64>());
    let (y, m, dia) = (p.next()?.ok()?, p.next()?.ok()?, p.next()?.ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&dia) || !(1900..=9999).contains(&y) {
        return None;
    }
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2.rem_euclid(400);
    let dias = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + dia - 1 - 719468;
    let mut s = dias + if f1904 { 24107 } else { 25569 };
    if !f1904 && s < 61 {
        s -= 1;
    }
    let mut k = 0.;
    for (x, u) in h.trim_end_matches('Z').split(':').zip([3600., 60., 1.]) {
        k += x.parse::<f64>().unwrap_or(0.) * u;
    }
    Some(s as f64 + k / 86400.)
}

struct Lectura<'a> {
    e: &'a Estilos,
    f1904: bool,
    textos: Arc<Textos>,
    rels: Relaciones,
}

impl Lectura<'_> {
    fn celdas(&self, l: &mut Lector<&mut dyn std::io::Read>, h: &mut Hoja, altos: &mut Vec<(u32, u32, f32)>, autos: &mut Vec<u32>) -> Result<(), Error> {
        let mut en_orden = true;
        let r = self.celdas_sin_ordenar(l, h, altos, autos, &mut en_orden);
        // Also on error: what was read until then is shown.
        if !en_orden {
            reordenar(h);
        }
        h.celdas.shrink_to_fit();
        h.filas.shrink_to_fit();
        h.formulas.shrink_to_fit();
        h.textos.shrink_to_fit();
        r
    }

    fn celdas_sin_ordenar(&self, l: &mut Lector<&mut dyn std::io::Read>, h: &mut Hoja, altos: &mut Vec<(u32, u32, f32)>, autos: &mut Vec<u32>, en_orden: &mut bool) -> Result<(), Error> {
        let mut f: Option<u32> = None;
        let mut valor: Vec<u8> = vec![];
                loop {
            match l.sig()? {
                Ev::Abre if l.nombre() == b"row" => {
                    let n = match l.atr_num::<u32>("r") {
                        Some(r) if r >= 1 => r - 1,
                        _ => f.map_or(0, |f| f + 1),
                    };
                    if f.is_some_and(|a| n <= a) {
                        *en_orden = false;
                    }
                    f = Some(n);
                    let si = |b: Option<&[u8]>| matches!(b, Some(b"1" | b"true"));
                    let estilo = si(l.atr_b(b"customFormat")).then(|| l.atr_num::<u16>("s")).flatten();
                    let oculta = si(l.atr_b(b"hidden"));
                    let alto_fijo = si(l.atr_b(b"customHeight"));
                    let ht = l.atr_num::<f32>("ht").filter(|x| x.is_finite());
                    let nivel = l.atr_num::<u8>("outlineLevel").unwrap_or(0);
                    if n < MAX_FILAS {
                        h.esquema.filas.anadir(n, n + 1, nivel);
                        if si(l.atr_b(b"collapsed")) {
                            h.esquema.plegadas_f.insert(n);
                        }
                    }
                    let fila = Fila { num: n, ini: h.celdas.len() as u32, estilo };
                    let valida = n < MAX_FILAS;
                    let mut col = 0u32;
                    let mut auto = 0f32;
                    if valida {
                        h.filas.push(fila);
                    }
                    loop {
                        match l.sig()? {
                            Ev::Abre if l.nombre() == b"c" => {
                                let c = l
                                    .atr_b(b"r")
                                    .and_then(|r| std::str::from_utf8(r).ok())
                                    .and_then(referencia)
                                    .map_or(col, |r| r.1);
                                let estilo = l.atr_num::<u16>("s").unwrap_or(0);
                                let mut t = [0u8; 9];
                                let tb = l.atr_b(b"t").unwrap_or(b"n");
                                let nt = tb.len().min(9);
                                t[..nt].copy_from_slice(&tb[..nt]);
                                valor.clear();
                                let mut tiene_v = false;
                                let mut formula = None;
                                let mut propio: Option<String> = None;
                                loop {
                                    match l.sig()? {
                                        Ev::Abre => match l.nombre() {
                                            b"v" => {
                                                tiene_v = true;
                                                loop {
                                                    match l.sig()? {
                                                        Ev::Texto => valor.extend_from_slice(l.texto().as_bytes()),
                                                        Ev::Cierra => break,
                                                        Ev::Abre => {
                                                            l.texto_hasta_cierre()?;
                                                        }
                                                        Ev::Fin => return Err(Error::Danado("celda incompleta".into())),
                                                    }
                                                }
                                            }
                                            b"f" => {
                                                if matches!(l.atr_b(b"t"), Some(b"array" | b"dataTable")) {
                                                    let r = l.atr_b(b"ref").and_then(|r| std::str::from_utf8(r).ok()).and_then(Rango::leer);
                                                    h.matrices.extend(r.filter(|_| h.matrices.len() < 100_000));
                                                }
                                                let si = l.atr_num::<u32>("si").filter(|_| l.atr_b(b"t") == Some(b"shared"));
                                                let x = l.texto_hasta_cierre()?;
                                                formula = match si {
                                                    Some(i) => {
                                                        if !x.is_empty() {
                                                            h.bases.insert(i, (n, c as u16, x.into()));
                                                        }
                                                        Some(Formula::Compartida(i))
                                                    }
                                                    None if x.is_empty() => None,
                                                    None => Some(Formula::Propia(x.into())),
                                                };
                                            }
                                            b"is" => propio = Some(leer_si(l, self.e)?.0),
                                            _ => {
                                                l.texto_hasta_cierre()?;
                                            }
                                        },
                                        Ev::Cierra => break,
                                        Ev::Fin => return Err(Error::Danado("celda incompleta".into())),
                                        Ev::Texto => {}
                                    }
                                }
                                if !valida || c >= MAX_COLS {
                                    continue;
                                }
                                if c < col {
                                    *en_orden = false;
                                }
                                col = c + 1;
                                let es = std::str::from_utf8(&valor).unwrap_or("").trim();
                                let tipo_txt = &t[..nt];
                                let pon = |h: &mut Hoja, s: &str| -> Result<(Tipo, u64), Error> {
                                    let a = h.textos.len();
                                    let s = if s.len() >= 1 << 24 { "(texto demasiado largo)" } else { s };
                                    h.textos.push_str(s);
                                    Ok((Tipo::Propio, (a as u64) << 24 | s.len() as u64))
                                };
                                let (tipo, dato) = if let Some(x) = &propio {
                                    pon(h, x)?
                                } else if !tiene_v || valor.is_empty() && tipo_txt != b"str" {
                                    match &formula {
                                        Some(fo) => {
                                            h.sin_valor.insert((n, c));
                                            let x = match fo {
                                                Formula::Propia(x) => x.to_string(),
                                                Formula::Compartida(i) => h
                                                    .bases
                                                    .get(i)
                                                    .map(|b| funciones::desplazar(&b.2, n as i64 - b.0 as i64, c as i64 - b.1 as i64))
                                                    .unwrap_or_default(),
                                            };
                                            pon(h, &format!("={}", funciones::a_espanol(&x)))?
                                        }
                                        None => (Tipo::Vacia, 0),
                                    }
                                } else {
                                    match tipo_txt {
                                        b"s" => match es.parse::<usize>() {
                                            Ok(i) if i < self.textos.fin.len() => (Tipo::Compartido, i as u64),
                                            _ => (Tipo::Vacia, 0),
                                        },
                                        b"str" | b"inlineStr" => {
                                            let mut x = String::from_utf8_lossy(&valor).into_owned();
                                            escapes(&mut x);
                                            pon(h, &x)?
                                        }
                                        b"b" => (Tipo::Logico, (es == "1" || es == "true") as u64),
                                        b"e" => (
                                            Tipo::Error,
                                            ERRORES.iter().position(|x| x.0 == es).unwrap_or(99) as u64,
                                        ),
                                        b"d" => match fecha_iso(es, self.f1904) {
                                            Some(x) => (Tipo::Num, x.to_bits()),
                                            None => pon(h, es)?,
                                        },
                                        _ => match num(&valor) {
                                            Some(x) => (Tipo::Num, x.to_bits()),
                                            None => pon(h, es)?,
                                        },
                                    }
                                };
                                let con_formula = formula.is_some();
                                if let Some(x) = formula {
                                    h.formulas.push((n, c as u16, x));
                                }
                                if tipo == Tipo::Vacia && estilo == 0 && !con_formula {
                                    continue;
                                }
                                if h.celdas.len() >= u32::MAX as usize {
                                    return Err(Error::Grande);
                                }
                                let celda = Celda { dato, col: c as u16, estilo, tipo, formula: con_formula };
                                if tipo != Tipo::Vacia {
                                    h.usadas = (h.usadas.0.max(n + 1), h.usadas.1.max(c + 1));
                                    if ht.is_none() {
                                        auto = auto.max(self.alto_auto(h, &celda, h.ancho.tam(c)));
                                    }
                                }
                                h.celdas.push(celda);
                            }
                            Ev::Abre => {
                                l.texto_hasta_cierre()?;
                            }
                            Ev::Cierra => break,
                            Ev::Fin => return Err(Error::Danado("fila incompleta".into())),
                            Ev::Texto => {}
                        }
                    }
                    if valida && ht.is_some() && alto_fijo {
                        h.altos_fijos.push(n);
                    }
                    if valida {
                        let t = if oculta { Some(0.) } else { ht.map(|x| (x * 96. / 72.).clamp(0., 546.)).or((auto > h.alto.defecto as f32).then_some(auto)) };
                        if let Some(x) = ht.filter(|_| oculta) {
                            h.altos_previos.insert(n, (x * 96. / 72.).clamp(1., 546.));
                        }
                        if ht.is_none() && !oculta && auto > 0. {
                            autos.push(n);
                        }
                        if let Some(t) = t {
                            altos.push((n, n + 1, t));
                        }
                    }
                }
                Ev::Abre => {
                    l.texto_hasta_cierre()?;
                }
                Ev::Cierra => break,
                Ev::Fin => return Err(Error::Danado("hoja incompleta".into())),
                Ev::Texto => {}
            }
        }
        Ok(())
    }

    fn alto_auto(&self, h: &Hoja, c: &Celda, ancho: f64) -> f32 {
        alto_auto(self.e, &self.textos, h, c, ancho)
    }

    /// Merged cells appear after the cells: the rows that contain them are rebuilt.
    fn altos_combinadas(&self, h: &Hoja, altos: &mut [(u32, u32, f32)], autos: &[u32]) {
        let mut filas: std::collections::BTreeMap<u32, Vec<Rango>> = Default::default();
        for r in &h.combinadas {
            for f in r.f0..=r.f1.min(r.f0 + 1000) {
                if autos.binary_search(&f).is_ok() {
                    filas.entry(f).or_default().push(*r);
                }
            }
        }
        for x in altos.iter_mut() {
            let Some(v) = filas.get(&x.0) else { continue };
            let alto = h.fila(x.0).iter().filter(|c| c.tipo != Tipo::Vacia).map(|c| {
                let col = c.col as u32;
                match v.iter().find(|r| r.contiene(x.0, col)) {
                    // If it spans several rows, the text is spread among them.
                    Some(r) if r.f1 > r.f0 => 0.,
                    Some(r) => self.alto_auto(h, c, h.ancho.pos(r.c1 + 1) - h.ancho.pos(r.c0)),
                    None => self.alto_auto(h, c, h.ancho.tam(col)),
                }
            });
            x.2 = alto.fold(h.alto.defecto as f32, f32::max);
        }
    }

    fn comentarios(&self, p: &mut Paquete, h: &mut Hoja) {
        let mut hilos: std::collections::BTreeMap<(u32, u32), String> = Default::default();
        let recortar = |s: &str| s.trim().chars().take(4000).collect::<String>();
        for r in self.rels.values().filter(|r| r.tipo == "comments") {
            let Ok(n) = p.xml(&r.destino) else { continue };
            let autores: Vec<&str> = n.hijo("authors").iter().flat_map(|a| a.todos("author")).map(|a| a.texto.trim()).collect();
            for c in n.hijo("commentList").iter().flat_map(|l| l.todos("comment")).take(100_000) {
                let Some(q) = c.atr("ref").and_then(referencia) else { continue };
                let mut t = String::new();
                c.recorrer(&mut |x| if x.es("t") { t.push_str(&x.texto) });
                let autor = c.num::<usize>("authorId").and_then(|i| autores.get(i)).copied().unwrap_or("");
                // Excel usually repeats the author at the start of the text.
                if !autor.is_empty() && !t.trim_start().starts_with(autor) && !autor.starts_with("tc=") {
                    t = format!("{autor}:\n{t}");
                }
                h.comentarios.insert(q, recortar(&t));
            }
        }
        // The always-visible ones say so in their drawing.
        if !h.comentarios.is_empty() {
            for r in self.rels.values().filter(|r| r.tipo == "vmlDrawing") {
                if let Ok(n) = p.xml(&r.destino) {
                    h.notas_visibles.extend(crate::notas::visibles(&n).into_iter().filter(|q| h.comentarios.contains_key(q)));
                }
            }
        }
        // Modern comments also bring an old copy with a placeholder text.
        let personas: std::collections::HashMap<String, String> = match self.rels.values().any(|r| r.tipo == "threadedComment") {
            true => p.xml("xl/persons/person.xml").ok().iter().flat_map(|n| n.todos("person")).filter_map(|x| Some((x.atr("id")?.to_string(), x.atr("displayName")?.to_string()))).collect(),
            false => Default::default(),
        };
        for r in self.rels.values().filter(|r| r.tipo == "threadedComment") {
            let Ok(n) = p.xml(&r.destino) else { continue };
            for c in n.todos("threadedComment").take(100_000) {
                let (Some(q), Some(t)) = (c.atr("ref").and_then(referencia), c.hijo("text")) else { continue };
                let quien = c.atr("personId").and_then(|i| personas.get(i)).map(|n| format!("{n}:\n")).unwrap_or_default();
                let e = hilos.entry(q).or_default();
                if !e.is_empty() {
                    e.push_str("\n\n");
                }
                e.push_str(&format!("{quien}{}", recortar(&t.texto)));
            }
        }
        h.comentarios.extend(hilos);
    }
    fn hoja(&self, p: &mut Paquete, parte: &str, h: &mut Hoja) -> Result<(), Error> {
        let mut dibujo = None;
        let mut tablas = vec![];
        p.con_parte(parte, |r| {
            let mut l = Lector::nuevo(r)?;
            let (mut altos, mut autos) = (vec![], vec![]);
            let mut def_ancho = 64f64;
            let mut orden_cf = 0;
            let mut dentro = false;
            loop {
                match l.sig()? {
                    Ev::Fin => break,
                    Ev::Abre if !dentro => dentro = true,
                    Ev::Abre => {
                        let nombre = l.nombre().to_vec();
                        if nombre == b"sheetData" {
                            self.celdas(&mut l, h, &mut altos, &mut autos)?;
                            continue;
                        }
                        if !matches!(
                            &nombre[..],
                            b"sheetPr" | b"sheetProtection" | b"sheetViews" | b"sheetFormatPr" | b"cols" | b"mergeCells" | b"hyperlinks"
                                | b"conditionalFormatting" | b"dataValidations" | b"autoFilter" | b"drawing" | b"legacyDrawing" | b"tableParts"
                                | b"pageMargins" | b"pageSetup" | b"printOptions" | b"headerFooter" | b"rowBreaks" | b"colBreaks"
                                | b"extLst" | b"oleObjects" | b"controls" | b"dimension"
                        ) {
                            l.texto_hasta_cierre()?;
                            continue;
                        }
                        let n = l.nodo()?;
                        match &nombre[..] {
                            b"sheetPr" => {
                                h.color_pestana = n.hijo("tabColor").and_then(|c| self.e.color(c));
                                if let Some(o) = n.hijo("outlinePr") {
                                    h.esquema.debajo = !matches!(o.atr("summaryBelow"), Some("0" | "false"));
                                    h.esquema.derecha = !matches!(o.atr("summaryRight"), Some("0" | "false"));
                                }
                                if n.hijo("pageSetUpPr").and_then(|p| p.atr("fitToPage")).is_some_and(|f| f == "1" || f == "true") {
                                    h.impresion.ajustar = Some((1, 1));
                                }
                            }
                            b"pageMargins" => {
                                for (i, k) in ["left", "right", "top", "bottom", "header", "footer"].iter().enumerate() {
                                    if let Some(x) = n.num::<f32>(k).filter(|x| (0.0..10.).contains(x)) {
                                        h.impresion.margen[i] = x * 72.;
                                    }
                                }
                            }
                            b"printOptions" => {
                                let si = |k: &str| matches!(n.atr(k), Some("1" | "true"));
                                h.impresion.cuadricula = si("gridLines");
                                h.impresion.centrada = (si("horizontalCentered"), si("verticalCentered"));
                            }
                            b"pageSetup" => {
                                // Windows paper numbers; anything else, A4.
                                let (a, b) = match n.num::<u32>("paperSize") {
                                    Some(1 | 2) => (612., 792.),
                                    Some(5) => (612., 1008.),
                                    Some(8) => (841.9, 1190.6),
                                    Some(11) => (419.5, 595.3),
                                    _ => (595.3, 841.9),
                                };
                                h.impresion.papel = if n.atr("orientation") == Some("landscape") { (b, a) } else { (a, b) };
                                h.impresion.escala = n.num::<f32>("scale").unwrap_or(100.).clamp(10., 400.) / 100.;
                                if let Some(x) = &mut h.impresion.ajustar {
                                    *x = (n.num("fitToWidth").unwrap_or(1), n.num("fitToHeight").unwrap_or(1));
                                }
                            }
                            b"headerFooter" => {
                                let t = |k: &str| n.hijo(k).map(|x| x.texto.to_string()).unwrap_or_default();
                                (h.impresion.cabecera, h.impresion.pie) = (t("oddHeader"), t("oddFooter"));
                            }
                            b"rowBreaks" | b"colBreaks" => {
                                let v = n.todos("brk").filter(|b| matches!(b.atr("man"), Some("1" | "true"))).filter_map(|b| b.num("id")).take(5000).collect();
                                *(if nombre == b"rowBreaks" { &mut h.impresion.saltos.0 } else { &mut h.impresion.saltos.1 }) = v;
                            }
                            b"sheetProtection" => {
                                h.protegida = matches!(n.atr("sheet"), Some("1" | "true"));
                                let atr = |k: &str| n.atr(k).map(String::from);
                                h.permisos = crate::proteccion::Permisos::leer(&atr);
                                h.claves = crate::proteccion::leer_claves(&atr, false);
                            }
                            b"sheetViews" => {
                                let Some(v) = n.hijo("sheetView") else { continue };
                                h.cuadricula = v.atr("showGridLines") != Some("0");
                                h.zoom = v.num::<f32>("zoomScale").unwrap_or(100.).clamp(10., 400.) / 100.;
                                if let Some(o) = v.atr("topLeftCell").and_then(referencia) {
                                    h.origen = o;
                                }
                                if let Some(q) = v.hijo("pane").filter(|q| q.atr("state").is_some_and(|s| s.starts_with("frozen"))) {
                                    let k = |a: &str| q.num::<f64>(a).unwrap_or(0.).clamp(0., 1000.) as u32;
                                    h.fijas = (k("ySplit"), k("xSplit"));
                                    if let Some(o) = q.atr("topLeftCell").and_then(referencia) {
                                        h.origen = o;
                                    }
                                }
                                h.division = v.hijo("pane").and_then(crate::split::read_pane).unwrap_or_default();
                                if v.atr("rightToLeft") == Some("1") {
                                    h.avisos.push("hoja de derecha a izquierda mostrada al revés".into());
                                }
                            }
                            b"sheetFormatPr" => {
                                if let Some(x) = n.num::<f64>("defaultRowHeight").filter(|x| *x > 0. && *x < 410.) {
                                    h.alto = Eje::nuevo(x * 96. / 72., vec![]);
                                }
                                if n.atr("zeroHeight") == Some("1") {
                                    h.alto = Eje::nuevo(0., vec![]);
                                }
                                if let Some(x) = n.num::<f64>("defaultColWidth").filter(|x| *x >= 0. && *x < 256.) {
                                    def_ancho = (x * 7.).round();
                                } else if let Some(x) = n.num::<f64>("baseColWidth").filter(|x| *x >= 0. && *x < 256.) {
                                    def_ancho = ((x * 7. + 5.) / 8.).ceil() * 8.;
                                }
                                h.ancho = Eje::nuevo(def_ancho, vec![]);
                            }
                            b"cols" => {
                                let mut v = vec![];
                                for c in n.todos("col") {
                                    let (Some(a), Some(b)) = (c.num::<u32>("min"), c.num::<u32>("max")) else { continue };
                                    if a == 0 || b < a || a > MAX_COLS {
                                        continue;
                                    }
                                    let b = b.min(MAX_COLS);
                                    let oculta = c.atr("hidden") == Some("1");
                                    let w = c.num::<f32>("width").filter(|w| w.is_finite()).map_or(def_ancho as f32, |w| (w * 7.).round());
                                    v.push((a - 1, b, if oculta { 0. } else { w.clamp(0., 1790.) }));
                                    if let Some(s) = c.num::<u16>("style").filter(|s| *s > 0) {
                                        h.estilos_col.push((a - 1, b - 1, s));
                                    }
                                    h.esquema.columnas.anadir(a - 1, b, c.num::<u8>("outlineLevel").unwrap_or(0));
                                    if c.atr("collapsed").is_some_and(|x| x == "1" || x == "true") {
                                        h.esquema.plegadas_c.insert(a - 1);
                                    }
                                }
                                h.ancho = Eje::nuevo(def_ancho, v);
                            }
                            b"mergeCells" => {
                                h.combinadas = n.todos("mergeCell").filter_map(|m| Rango::leer(m.atr("ref")?)).collect();
                            }
                            b"hyperlinks" => {
                                for x in n.todos("hyperlink") {
                                    let Some(rango) = x.atr("ref").and_then(Rango::leer) else { continue };
                                    let fuera = x.rel("id").and_then(|i| self.rels.get(i)).map(|r| r.destino.clone());
                                    let destino = match (fuera, x.atr("location")) {
                                        (Some(d), Some(loc)) => format!("{d}#{loc}"),
                                        (Some(d), None) => d,
                                        (None, Some(loc)) => format!("#{loc}"),
                                        _ => continue,
                                    };
                                    h.enlaces.push(Enlace { rango, destino });
                                }
                            }
                            b"conditionalFormatting" => {
                                let v = condicional::leer(&n, &|c| self.e.color(c), &mut h.avisos, &mut orden_cf);
                                h.condicional.extend(v);
                            }
                            b"dataValidations" => h.validaciones = crate::validacion::leer(&n),
                            b"autoFilter" => h.filtro = crate::filtro::Filtro::leer(&n),
                            b"drawing" => dibujo = n.rel("id").map(String::from),
                            b"tableParts" => tablas = n.todos("tablePart").filter_map(|t| Some(t.rel("id")?.to_string())).collect(),
                            b"extLst" => {
                                if n.buscar("sparklineGroup").is_some() {
                                    h.minigraficos = crate::minigraficos::leer(&n, &|c| self.e.color(c));
                                }
                                let mut otras = false;
                                n.recorrer(&mut |x| otras |= x.es("cfRule") && x.atr("type").is_some_and(|t| t != "dataBar"));
                                if otras {
                                    h.avisos.push("regla de formato condicional no compatible".into());
                                }
                            }
                            b"oleObjects" | b"controls" => h.avisos.push("controles u objetos incrustados no visibles".into()),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            if !h.combinadas.is_empty() && !autos.is_empty() {
                autos.sort_unstable();
                self.altos_combinadas(h, &mut altos, &autos);
            }
            h.alto = Eje::nuevo(h.alto.defecto, altos);
            Ok(())
        })?;
        condicional::ordenar(&mut h.condicional);
        self.comentarios(p, h);
        if self.rels.values().any(|r| r.tipo == "pivotTable") {
            for r in self.rels.values().filter(|r| r.tipo == "pivotTable") {
                // If it is not known where it is, the whole sheet is protected.
                let g = p.xml(&r.destino).ok().and_then(|n| Rango::leer(n.hijo("location")?.atr("ref")?));
                h.dinamicas.push(g.unwrap_or(Rango { f0: 0, c0: 0, f1: MAX_FILAS - 1, c1: MAX_COLS - 1 }));
                h.partes_dinamicas.push(r.destino.clone());
            }
        }
        for t in tablas {
            let Some(r) = self.rels.get(&t) else { continue };
            if let Some(t) = p.xml(&r.destino).ok().and_then(|n| tabla(&n, &self.e.tema)) {
                h.tablas.push(t);
            }
        }
        if let Some(r) = dibujo.and_then(|d| self.rels.get(&d)) {
            if dibujos(p, &r.destino, &self.e.tema, h).is_err() {
                h.avisos.push("no se pudieron leer las imágenes y gráficos".into());
            }
        }
        for o in &h.objetos {
            let q = match &o.ancla {
                Ancla::Dos(_, b) => *b,
                Ancla::Una(a, w, al) => Punto {
                    col: h.ancho.indice(h.ancho.pos(a.col) + a.dx + w, MAX_COLS),
                    fila: h.alto.indice(h.alto.pos(a.fila) + a.dy + al, MAX_FILAS),
                    ..*a
                },
            };
            h.usadas = (h.usadas.0.max(q.fila + 1), h.usadas.1.max(q.col + 1));
        }
        h.avisos.sort();
        h.avisos.dedup();
        Ok(())
    }
}

/// Approximate height of a row for that cell to fit. Zero if the usual one is enough.
pub(crate) fn alto_auto(estilos: &Estilos, textos: &Textos, h: &Hoja, c: &Celda, ancho: f64) -> f32 {
    let e = estilos.estilo(c.estilo);
    let t = estilos.fuente(e).tam;
    let linea = t * 96. / 72. * 1.25 + 1.7;
    let (a, n) = ((c.dato >> 24) as usize, (c.dato & 0xFF_FFFF) as usize);
    let s = match c.tipo {
        Tipo::Propio if e.ajustar => h.textos.get(a..a + n).unwrap_or(""),
        Tipo::Compartido if e.ajustar => textos.get(c.dato as usize),
        _ => return if t > 11. { linea } else { 0. },
    };
    let cab = (ancho as f32 / (t * 0.68)).max(1.);
    let lineas: f32 = s.lines().map(|l| l.chars().count() as f32).map(|n| if n * t * 0.6 <= ancho as f32 { 1. } else { (n / cab).ceil() }).sum();
    (lineas * linea).min(546.)
}

/// Parts of the sheets, in workbook order.
pub(crate) fn partes(q: &mut Paquete, libro: &str) -> Result<Vec<String>, Error> {
    let rels = q.relaciones(libro);
    let n = q.xml(libro)?;
    Ok(n.hijo("sheets").map(|s| s.hijos.iter().filter_map(|s| Some(rels.get(s.rel("id")?)?.destino.clone())).collect()).unwrap_or_default())
}

fn reordenar(h: &mut Hoja) {
    let mut v: Vec<(Fila, Vec<Celda>)> = (0..h.filas.len()).map(|i| (h.filas[i], h.rango_fila(i).to_vec())).collect();
    v.sort_by_key(|x| x.0.num);
    h.filas.clear();
    h.celdas.clear();
    let mut i = 0;
    while i < v.len() {
        let (mut f, mut c) = (v[i].0, std::mem::take(&mut v[i].1));
        i += 1;
        while i < v.len() && v[i].0.num == f.num {
            c.append(&mut v[i].1);
            i += 1;
        }
        c.sort_by_key(|x| x.col);
        c.dedup_by_key(|x| x.col);
        f.ini = h.celdas.len() as u32;
        h.filas.push(f);
        h.celdas.append(&mut c);
    }
    h.formulas.sort_by_key(|x| (x.0, x.1));
}

fn tabla(n: &Nodo, t: &ooxml::tema::Tema) -> Option<Tabla> {
    let estilo = n.hijo("tableStyleInfo");
    let color = estilo.and_then(|e| e.atr("name")).and_then(|s| {
        let s = s.strip_prefix("TableStyle")?;
        let (i, k) = if let Some(k) = s.strip_prefix("Light") {
            (Intensidad::Clara, k)
        } else if let Some(k) = s.strip_prefix("Medium") {
            (Intensidad::Media, k)
        } else {
            (Intensidad::Oscura, s.strip_prefix("Dark")?)
        };
        let k: usize = k.parse().ok()?;
        let a = k.checked_sub(1)? % 7;
        Some((i, if a == 0 { t.colores[0] } else { t.colores[3 + a] }))
    });
    Some(Tabla {
        nombre: n.atr("displayName").or(n.atr("name")).unwrap_or("").into(),
        columnas: n.hijo("tableColumns").map(|c| c.todos("tableColumn").map(|c| c.atr("name").unwrap_or("").replace("_x000a_", "\n")).collect()).unwrap_or_default(),
        rango: Rango::leer(n.atr("ref")?)?,
        cabecera: n.atr("headerRowCount") != Some("0"),
        totales: n.num::<u32>("totalsRowCount").unwrap_or(0) > 0,
        franjas: estilo.is_some_and(|e| e.atr("showRowStripes") == Some("1")),
        estilo: color,
    })
}

fn dibujos(p: &mut Paquete, parte: &str, tema: &ooxml::tema::Tema, h: &mut Hoja) -> Result<(), Error> {
    let n = p.xml(parte)?;
    let rels = p.relaciones(parte);
    let mut cache: std::collections::HashMap<String, Arc<Vec<u8>>> = Default::default();
    for (i, a) in n.hijos.iter().take(5000).enumerate() {
        let punto = |k: &str| {
            let q = a.hijo(k)?;
            let v = |k: &str| q.hijo(k)?.texto.trim().parse::<f64>().ok().filter(|x| x.is_finite());
            Some(Punto {
                col: v("col")?.clamp(0., MAX_COLS as f64 - 1.) as u32,
                dx: v("colOff").unwrap_or(0.) / EMU,
                fila: v("row")?.clamp(0., MAX_FILAS as f64 - 1.) as u32,
                dy: v("rowOff").unwrap_or(0.) / EMU,
            })
        };
        let medida = |k: &str, x: &str| a.hijo(k).and_then(|e| e.num::<f64>(x)).unwrap_or(0.).clamp(0., 1e9) / EMU;
        let ancla = match &*a.nombre {
            "twoCellAnchor" => match (punto("from"), punto("to")) {
                (Some(x), Some(y)) => Ancla::Dos(x, y),
                _ => continue,
            },
            "oneCellAnchor" => match punto("from") {
                Some(x) => Ancla::Una(x, medida("ext", "cx"), medida("ext", "cy")),
                None => continue,
            },
            // A position on the sheet: as the cell it falls in, so it is drawn there.
            "absoluteAnchor" => Ancla::Una(crate::objetos::punto(h, medida("pos", "x"), medida("pos", "y")), medida("ext", "cx"), medida("ext", "cy")),
            _ => continue,
        };
        let contenido = if let Some(x) = a.hijo("pic") {
            match x.buscar("blip").and_then(|b| b.rel("embed")).and_then(|i| rels.get(i)) {
                Some(r) if !r.externa => {
                    let d = match cache.get(&r.destino) {
                        Some(d) => Some(d.clone()),
                        None => p.parte(&r.destino).ok().map(|b| {
                            let b = Arc::new(b);
                            cache.insert(r.destino.clone(), b.clone());
                            b
                        }),
                    };
                    d.map_or(Contenido::Otro("Imagen dañada".into()), Contenido::Imagen)
                }
                _ => Contenido::Otro("Imagen externa".into()),
            }
        } else if let Some(x) = a.hijo("graphicFrame") {
            let g = x.buscar("chart").and_then(|c| c.rel("id")).and_then(|i| rels.get(i));
            match g.and_then(|r| p.xml(&r.destino).ok()) {
                Some(g) => {
                    let g = ooxml::grafico::leer(&g, tema);
                    h.avisos.extend(g.avisos.iter().cloned());
                    Contenido::Grafico(g.into())
                }
                None => Contenido::Otro("Objeto no compatible".into()),
            }
        } else if let Some(x) = a.hijo("sp") {
            let sp = x.hijo("spPr");
            let relleno = sp.and_then(|s| s.hijo("solidFill")).and_then(|f| tema.color_dml(f));
            let sin = sp.is_some_and(|s| s.hijo("noFill").is_some());
            Contenido::Forma {
                texto: x.hijo("txBody").map(ooxml::grafico::texto_dml).unwrap_or_default(),
                relleno: relleno.or_else(|| (!sin).then(|| x.ruta(&["style", "fillRef"]).and_then(|f| tema.color_dml(f))).flatten()),
                borde: sp.and_then(|s| s.ruta(&["ln", "solidFill"])).and_then(|f| tema.color_dml(f)),
                color: x
                    .hijo("txBody")
                    .and_then(|t| t.buscar("solidFill"))
                    .and_then(|f| tema.color_dml(f))
                    .or_else(|| x.ruta(&["style", "fontRef"]).and_then(|f| tema.color_dml(f)))
                    .unwrap_or(0),
            }
        } else if a.hijo("cxnSp").is_some() {
            h.avisos.push("flechas y líneas no visibles".into());
            continue;
        } else if a.hijo("grpSp").is_some() {
            Contenido::Otro("Grupo de formas".into())
        } else {
            Contenido::Otro("Objeto no compatible".into())
        };
        if let Contenido::Otro(t) = &contenido {
            h.avisos.push(format!("{} no visible", t.to_lowercase()));
        }
        h.objetos.push(Objeto { ancla, contenido, n: i });
    }
    Ok(())
}

impl Libro {
    /// Reads the workbook. `avance` receives a (cheap) copy as soon as the active sheet can be shown.
    pub fn abrir(p: &Path, avance: &mut dyn FnMut(&Libro)) -> Result<Libro, Error> {
        Self::de_paquete(&mut Paquete::abrir(p)?, avance)
    }
    pub fn de_paquete(q: &mut Paquete, avance: &mut dyn FnMut(&Libro)) -> Result<Libro, Error> {
        let parte = q.principal()?;
        let n = q.xml(&parte)?;
        if !n.es("workbook") {
            return Err(Error::Danado("no es un libro de Excel".into()));
        }
        let rels = q.relaciones(&parte);
        let tema = q.tema(&rels);
        let de = |t: &str| rels.values().find(|r| r.tipo == t).map(|r| r.destino.clone());
        let mut l = Libro {
            f1904: n.hijo("workbookPr").is_some_and(|w| matches!(w.atr("date1904"), Some("1" | "true"))),
            ..Default::default()
        };
        let e = match de("styles").map(|s| q.xml(&s)) {
            Some(Ok(x)) => Estilos::leer(&x, tema),
            Some(Err(_)) => {
                l.avisos.push("no se pudieron leer los estilos".into());
                Estilos::basico(tema)
            }
            None => Estilos::basico(tema),
        };
        if e.desconocidos > 0 {
            l.avisos.push("formato de número no reconocido".into());
        }
        if let Some(s) = de("sharedStrings") {
            match leer_textos(q, &s, &e) {
                Ok(t) => l.textos = Arc::new(t),
                Err(Error::Grande) => return Err(Error::Grande),
                Err(_) => l.avisos.push("no se pudieron leer todos los textos".into()),
            }
        }
        l.estilos = Arc::new(e);
        if q.nombres().any(|n| n.ends_with("vbaproject.bin")) {
            l.avisos.push("las macros no se ejecutan".into());
        }
        let mut partes = vec![];
        for s in n.hijo("sheets").map(|s| s.hijos.as_slice()).unwrap_or(&[]) {
            let Some(r) = s.rel("id").and_then(|i| rels.get(i)) else { continue };
            l.hojas.push(Arc::new(Hoja {
                nombre: s.atr("name").unwrap_or("Hoja").into(),
                oculta: matches!(s.atr("state"), Some("hidden" | "veryHidden")),
                ..Default::default()
            }));
            partes.push(r.destino.clone());
        }
        let nombres = n.hijo("definedNames").map(|d| d.todos("definedName").filter_map(|d| {
            Some(Nombre { nombre: d.atr("name")?.into(), hoja: d.num("localSheetId"), formula: d.texto.trim().into() })
        }).collect());
        l.nombres = Arc::new(nombres.unwrap_or_default());
        if let Some(p) = n.hijo("workbookProtection") {
            l.estructura = matches!(p.atr("lockStructure"), Some("1" | "true"));
            l.claves_libro = crate::proteccion::leer_claves(&|k: &str| p.atr(k).map(String::from), true);
        }
        if partes.is_empty() {
            return Err(Error::Danado("el libro no tiene hojas".into()));
        }
        l.activa = n.ruta(&["bookViews", "workbookView"]).and_then(|v| v.num("activeTab")).unwrap_or(0);
        if l.hojas.get(l.activa).is_none_or(|h| h.oculta) {
            l.activa = l.hojas.iter().position(|h| !h.oculta).unwrap_or(0);
        }
        let mut orden: Vec<usize> = (0..partes.len()).collect();
        orden.swap(0, l.activa);
        for (k, i) in orden.into_iter().enumerate() {
            let parte = &partes[i];
            let mut h = (*l.hojas[i]).clone();
            q.renovar();
            let lec = Lectura { e: &l.estilos, f1904: l.f1904, textos: l.textos.clone(), rels: q.relaciones(parte) };
            let r = lec.hoja(q, parte, &mut h);
            h.incompleta = r.is_err();
            match r {
                Ok(()) => {}
                Err(Error::Grande) => h.avisos.push("hoja demasiado grande: se muestra incompleta".into()),
                Err(e) => h.avisos.push(format!("hoja dañada, se muestra lo que se pudo leer ({e})")),
            }
            h.cargada = true;
            l.hojas[i] = Arc::new(h);
            if k == 0 && partes.len() > 1 {
                avance(&l);
            }
        }
        let sin: Vec<_> = l.hojas.iter().enumerate().flat_map(|(i, h)| h.sin_valor.iter().map(move |p| (i, p.0, p.1))).collect();
        if !sin.is_empty() {
            let antes: Vec<usize> = l.hojas.iter().map(|h| h.sin_valor.len()).collect();
            recalculo::completar(&mut l, &sin);
            for (h, n) in l.hojas.iter_mut().zip(antes).filter(|x| x.1 > 0) {
                let quedan = h.sin_valor.len();
                let h = Arc::make_mut(h);
                if n > quedan {
                    h.avisos.push(format!("{} fórmulas sin resultado guardado, calculadas al abrir", n - quedan));
                }
                if quedan > 0 {
                    h.avisos.push(format!("{quedan} fórmulas sin resultado guardado: se muestra la fórmula"));
                }
            }
        }
        Ok(l)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::Write;

    fn libro(hoja: &str, extra: &[(&str, &str)], wb: &str) -> Libro {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("oficina-hoja-{}-{}.xlsx", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        let t = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let mut pon = |n: &str, s: &str| {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(s.as_bytes()).unwrap();
        };
        pon("_rels/.rels", &format!("<Relationships><Relationship Id='a' Type='{t}/officeDocument' Target='/xl/workbook.xml'/></Relationships>"));
        pon("xl/_rels/workbook.xml.rels", &format!("<Relationships><Relationship Id='h' Type='{t}/worksheet' Target='worksheets/h.xml'/><Relationship Id='s' Type='{t}/styles' Target='/xl/styles.xml'/><Relationship Id='t' Type='{t}/sharedStrings' Target='s.xml'/></Relationships>"));
        pon("xl/workbook.xml", &format!("<workbook>{wb}<sheets><sheet name='Uno' r:id='h'/></sheets></workbook>"));
        pon("xl/worksheets/h.xml", &format!("<worksheet>{hoja}</worksheet>"));
        for (n, s) in extra {
            pon(n, s);
        }
        z.finish().unwrap();
        let l = Libro::abrir(&p, &mut |_| {}).unwrap();
        std::fs::remove_file(p).unwrap();
        l
    }
    const ESTILOS: &str = "<styleSheet><numFmts><numFmt numFmtId='170' formatCode='0.0'/></numFmts><fonts><font/><font><b/><sz val='20'/></font></fonts><fills><fill/><fill><patternFill patternType='solid'><fgColor rgb='FFFF0000'/></patternFill></fill></fills><cellXfs><xf/><xf numFmtId='14' fillId='1'/><xf numFmtId='170' fontId='1'/></cellXfs><dxfs><dxf><fill><patternFill><bgColor rgb='FF00FF00'/></patternFill></fill></dxf></dxfs></styleSheet>";

    #[test]
    fn celdas_sin_referencia() {
        let l = libro("<sheetData><row><c><v>1</v></c><c><v>2</v></c></row><row><c t='inlineStr'><is><t>x</t></is></c></row></sheetData>", &[], "");
        let h = &l.hojas[0];
        assert_eq!((l.visible(h, 0, 1), l.visible(h, 1, 0)), ("2".into(), "x".into()));
    }
    #[test]
    fn hoja_dispersa_no_agota_memoria() {
        let l = libro("<cols><col min='1' max='16384' width='10' style='1'/></cols><sheetData><row r='1048576'><c r='XFD1048576'><v>7</v></c></row></sheetData>", &[("xl/styles.xml", ESTILOS)], "");
        let h = &l.hojas[0];
        assert_eq!(h.num_celdas(), 1);
        assert_eq!(l.visible(h, 1_048_575, 16_383), "7");
        assert_eq!(h.estilo(5, 5), 1);
        assert_eq!(h.ancho.tam(9), 70.);
    }
    #[test]
    fn desorden_y_repetidas() {
        let l = libro("<sheetData><row r='3'><c r='B3'><v>3</v></c><c r='A3'><v>1</v></c></row><row r='1'><c r='A1'><v>9</v></c></row></sheetData>", &[], "");
        let h = &l.hojas[0];
        assert_eq!((l.visible(h, 0, 0), l.visible(h, 2, 0), l.visible(h, 2, 1)), ("9".into(), "1".into(), "3".into()));
    }
    #[test]
    fn cortada_y_desordenada() {
        let l = libro("<sheetData><row r='2'><c r='C2'><v>3</v></c><c r='A2'><v>1</v></c></row><row r='1'><c r='A1'><v>9</v></c></row><row r='5'><c", &[], "");
        let h = &l.hojas[0];
        assert_eq!((l.visible(h, 0, 0), l.visible(h, 1, 0), l.visible(h, 1, 2)), ("9".into(), "1".into(), "3".into()));
        assert!(h.avisos[0].contains("dañada"));
    }
    #[test]
    fn estilos_textos_fechas() {
        let l = libro(
            "<sheetData><row r='1'><c r='A1' s='1'><v>0</v></c><c r='B1' t='s'><v>1</v></c><c r='C1' t='b'><v>1</v></c><c r='D1' t='e'><v>#N/A</v></c><c r='E1' s='2'><v>2.25</v></c></row></sheetData>",
            &[("xl/styles.xml", ESTILOS), ("xl/s.xml", "<sst><si><t>a</t></si><si><r><t>ne</t></r><r><rPr><b/></rPr><t>gro</t></r><rPh><t>no</t></rPh></si></sst>")],
            "<workbookPr date1904='1'/>",
        );
        let h = &l.hojas[0];
        let v: Vec<_> = (0..5).map(|c| l.visible(h, 0, c)).collect();
        assert_eq!(v, ["01/01/1904", "negro", "VERDADERO", "#N/D", "2,3"]);
        assert_eq!(l.ricos(h.celda(0, 1).unwrap()).unwrap()[1].ini, 2);
        assert_eq!(l.estilos.estilo(1).relleno, Some(0xFF0000));
        assert!(h.alto.tam(0) > 30.);
    }
    #[test]
    fn formulas() {
        let l = libro("<sheetData><row r='1'><c r='A1'><f t='shared' ref='A1:A2' si='0'>SUM(B1,$C$1)</f><v>3</v></c></row><row r='2'><c r='A2'><f t='shared' si='0'/><v>4</v></c><c r='B2'><f>1.5+A1</f></c><c r='C2'><f>B2*2</f></c><c r='D2'><f>CONVERT(1,\"m\",\"cm\")</f></c><c r='E2'><f>E2+1</f></c></row></sheetData>", &[], "");
        let h = &l.hojas[0];
        assert_eq!(l.editable(h, 1, 0), "=SUMA(B2;$C$1)");
        assert_eq!(l.visible(h, 1, 1), "4,5");
        assert_eq!(l.visible(h, 1, 2), "9");
        assert_eq!(l.visible(h, 1, 3), "=CONVERTIR(1;\"m\";\"cm\")");
        assert_eq!(l.visible(h, 1, 4), "=E2+1");
        assert_eq!(h.avisos.len(), 2);
    }
    #[test]
    fn condicional_y_combinadas() {
        let cf = "<conditionalFormatting sqref='A1:A4'><cfRule type='cellIs' operator='greaterThan' dxfId='0' priority='1'><formula>2</formula></cfRule></conditionalFormatting>\
        <conditionalFormatting sqref='B1:B4'><cfRule type='expression' dxfId='0' priority='2'><formula>AND($A1&lt;3,MOD(ROW(),2)=0)</formula></cfRule></conditionalFormatting>\
        <conditionalFormatting sqref='C1:C4'><cfRule type='colorScale' priority='3'><colorScale><cfvo type='min'/><cfvo type='max'/><color rgb='FF000000'/><color rgb='FFFFFFFF'/></colorScale></cfRule></conditionalFormatting>\
        <conditionalFormatting sqref='D1'><cfRule type='iconSet' priority='4'/></conditionalFormatting>";
        let filas: String = (1..=4).map(|i| format!("<row r='{i}'><c r='A{i}'><v>{i}</v></c><c r='C{i}'><v>{i}</v></c></row>")).collect();
        let l = libro(&format!("<sheetData>{filas}</sheetData><mergeCells><mergeCell ref='E1:F2'/></mergeCells>{cf}"), &[("xl/styles.xml", ESTILOS)], "");
        let h = &l.hojas[0];
        let r = |f, c| condicional::efecto(&l, h, f, c).and_then(|e| e.dif.relleno);
        assert_eq!((0..4).map(|f| r(f, 0)).collect::<Vec<_>>(), [None, None, Some(0xFF00), Some(0xFF00)]);
        assert_eq!((0..4).map(|f| r(f, 1)).collect::<Vec<_>>(), [None, Some(0xFF00), None, None]);
        assert_eq!((r(0, 2), r(3, 2)), (Some(0), Some(0xFFFFFF)));
        assert_eq!(h.combinada(1, 5), Rango::leer("E1:F2"));
        assert_eq!(h.avisos, ["regla de formato condicional no compatible"]);
    }
    #[test]
    fn iso() {
        assert_eq!(fecha_iso("2023-03-15T12:00:00", false), Some(45000.5));
        assert_eq!(fecha_iso("1900-01-01", false), Some(1.));
    }
    #[test]
    fn escapes_de_excel() {
        let mut s = "a_x000D__x000A_b_x1".to_string();
        escapes(&mut s);
        assert_eq!(s, "a\nb_x1");
    }
}
