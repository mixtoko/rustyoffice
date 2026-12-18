//! Spelling in RustyCalc (cells, and the cell being edited) and RustyImpress (slide texts
//! and speaker notes): the right-click word, the F7 walk and the underlines of text fields.
use super::*;
use ::hoja::Tipo;
use presentacion::edicion::PosT;
use crate::interfaz::proyector::VistaLaminas;
#[cfg(test)]
use crate::vista_word::ortografia::tramos_errata;

impl App {
    /// Red wavy lines under the unknown words of a text field as it was drawn: the cell
    /// being edited (`notas` none) or the speaker notes of a slide.
    pub(in crate::interfaz) fn subrayar_campo(&mut self, o: &mut Vec<Orden>, texto: &str, e: &barra::Escrito, cur: Option<usize>, notas: Option<usize>) {
        if notas.is_none() && texto.trim_start().starts_with(['=', '+', '-', '@']) {
            return;
        }
        let idioma = self.idioma_elegido().flatten();
        let campos = &mut self.orto.campos;
        if campos.idioma != idioma {
            campos.idioma = idioma;
            campos.olvidar();
        }
        campos.empezar();
        let Some(m) = campos.marcas(texto) else { return };
        let k = &e.cara;
        o.push(Orden::Recorte { x: e.caja[0] - 1., y: e.caja[1], w: e.caja[2] + 2., h: e.caja[3] });
        for &(a, b) in m.iter() {
            let (a, b) = (a as usize, b as usize);
            if cur.is_some_and(|c| a <= c && c <= b) {
                continue;
            }
            let l = texto[..a].matches('\n').count();
            let ini = texto[..a].rfind('\n').map_or(0, |i| i + 1);
            let fin = texto[a..].find('\n').map_or(texto.len(), |i| a + i);
            let forma = self.fuentes.formar(k, &texto[ini..fin]);
            let x = e.caja[0] - e.dx;
            let (xa, xb) = (x + forma.x_de(a - ini) * e.tam, x + forma.x_de(b - ini) * e.tam);
            let base = e.y0 + l as f32 * e.paso + (k.ascenso + k.entrelinea) * e.tam;
            if base < e.caja[1] || base - e.tam > e.caja[1] + e.caja[3] {
                continue;
            }
            crate::vista_word::ortografia::ondulada(o, xa, xb, base + e.tam * 0.16, 1.);
            let donde = match notas {
                Some(i) => Donde::Notas { i, a, b },
                None => Donde::Campo { a, b },
            };
            self.orto.vistos.push(([xa, base - e.tam, xb - xa, e.tam * 1.3], donde, texto[a..b].to_string()));
        }
        o.push(Orden::FinRecorte);
    }
    /// Right click on an underlined word of a text field: its menu, keeping the field open.
    pub(in crate::interfaz) fn menu_palabra_campo(&mut self, x: f32, y: f32) -> bool {
        self.orto.vistos.iter().any(|v| crate::dentro(v.0, x, y)) && self.menu_palabra(x, y)
    }
    /// Unknown word under a point, in a workbook or a presentation.
    pub(super) fn palabra_otra_en(&mut self, x: f32, y: f32) -> Option<(Donde, String, String)> {
        let codigo = self.orto.campos.codigo();
        if let Some((_, d, w)) = self.orto.vistos.iter().find(|v| crate::dentro(v.0, x, y)) {
            return Some((d.clone(), w.clone(), codigo));
        }
        let f = &mut self.fuentes;
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista)? {
            Vista::Hoja(v) => {
                let s = *v.orto.vistos.borrow().iter().find(|s| crate::dentro(s.caja, x, y))?;
                let h = v.hoja()?;
                let w = v.libro.crudo(&h, h.celda(s.fila, s.col)?).get(s.a as usize..s.b as usize)?.to_string();
                v.ir_a_celda(s.fila, s.col);
                Some((Donde::Celda { hoja: v.idx, f: s.fila, c: s.col, a: s.a as usize, b: s.b as usize }, w, v.orto.codigo()))
            }
            Vista::Laminas(v) => {
                let e = v.errata_en(x, y, f)?;
                let (w, idioma) = (e.palabra.clone(), e.idioma.clone());
                Some((Donde::Diapo { i: v.actual, errata: e, pos: None }, w, idioma))
            }
            _ => None,
        }
    }
    /// Changes a word in a cell, a text field, a slide or the notes.
    pub(super) fn cambiar_otra(&mut self, donde: &Donde, w: &str, nueva: &str) -> Result<(), String> {
        match donde {
            Donde::Campo { a, b } => {
                let editando = self.editando();
                let c = match self.pestanas.get_mut(self.actual) {
                    Some(p) if editando => p.celda.as_mut().map(|c| &mut c.campo),
                    Some(p) => match &mut p.vista {
                        Vista::Laminas(v) => v.notas_campo.as_mut(),
                        _ => None,
                    },
                    None => None,
                };
                let c = c.ok_or("ya no se está escribiendo")?;
                if c.texto.get(*a..*b) != Some(w) {
                    return Err("el texto ha cambiado".into());
                }
                c.texto.replace_range(*a..*b, nueva);
                c.poner(a + nueva.len(), false);
                self.marcar();
                Ok(())
            }
            Donde::Celda { hoja, f, c, a, b } => {
                let (hoja, f, c, a, b) = (*hoja, *f, *c, *a, *b);
                let v = self.vista_hoja().ok_or("no es una hoja")?;
                let h = v.libro.hojas.get(hoja).cloned().ok_or("la hoja ya no está")?;
                let crudo = h.celda(f, c).map(|x| v.libro.crudo(&h, x).to_string()).unwrap_or_default();
                if crudo.get(a..b) != Some(w) {
                    return Err("la celda ha cambiado".into());
                }
                // What the cell editor would show: the same text, maybe with a mark before it.
                let mut nuevo = v.libro.para_editar(&h, f, c);
                let d = nuevo.len().checked_sub(crudo.len()).filter(|&d| nuevo[d..] == crudo).ok_or("la celda no se puede cambiar")?;
                nuevo.replace_range(a + d..b + d, nueva);
                if self.editar(|e, v| e.escribir(&mut v.libro, hoja, vec![(f, c, nuevo)])).is_none() {
                    return Err("no se ha podido cambiar la celda".into());
                }
                self.marcar();
                Ok(())
            }
            Donde::Diapo { i, errata, pos } => {
                self.preparar_laminas()?;
                let v = self.laminas_y_fuentes().ok_or("no es una presentación")?;
                if v.0.actual != *i {
                    v.0.ir(*i)?;
                }
                let (id, cuerpo, a, b) = pos.or_else(|| v.0.ubicar(errata, v.1)).ok_or("el texto ha cambiado")?;
                let i = v.0.actual;
                let e = v.0.editor.as_mut().ok_or("no se puede editar")?;
                if e.logico(i, cuerpo, a.p).get(a.i..b.i) != Some(w) {
                    return Err("el texto ha cambiado".into());
                }
                v.0.escribir_en(id, None, b);
                let n = nueva.to_string();
                self.en_texto(|e, i, t| {
                    e.cerrar_grupo();
                    let (cuerpo, _) = e.escribir(i, t.forma, t.cuerpo, a, b, &n, &[])?;
                    e.cerrar_grupo();
                    Ok((cuerpo, PosT { p: a.p, i: a.i + n.len() }))
                });
                Ok(())
            }
            Donde::Notas { i, a, b } => {
                self.preparar_laminas()?;
                let v = self.laminas().ok_or("no es una presentación")?;
                v.cambiar_notas(*i, *a, *b, w, nueva)?;
                self.marcar();
                Ok(())
            }
            Donde::Word { .. } => Ok(()),
        }
    }
    /// The presentation and the fonts, both borrowed.
    fn laminas_y_fuentes(&mut self) -> Option<(&mut VistaLaminas, &mut Fuentes)> {
        let f = &mut self.fuentes;
        match &mut self.pestanas.get_mut(self.actual)?.vista {
            Vista::Laminas(v) => Some((v, f)),
            _ => None,
        }
    }
    /// Where F7 starts: the active cell, or the slide in view.
    pub(super) fn inicio_otra(&mut self) -> (usize, usize, usize) {
        match self.pestanas.get(self.actual).map(|p| &p.vista) {
            Some(Vista::Hoja(v)) => v.seleccion().map_or((v.idx, 0, 0), |(_, (f, c))| (v.idx, (f as usize) << 16 | c as usize, 0)),
            Some(Vista::Laminas(v)) => (v.actual, 0, 0),
            _ => (0, 0, 0),
        }
    }
    /// Next unknown word from a place up to another; `Err` while a dictionary loads.
    pub(super) fn siguiente_otra(&mut self, desde: (usize, usize, usize), hasta: Option<(usize, usize, usize)>) -> Result<Option<(Donde, String, String)>, ()> {
        let dentro = |k: (usize, usize, usize)| k >= desde && hasta.is_none_or(|h| k < h);
        let idioma = self.idioma_elegido().flatten();
        if self.orto.campos.idioma != idioma {
            self.orto.campos.idioma = idioma;
            self.orto.campos.olvidar();
        }
        let campos = &self.orto.campos;
        let f = &mut self.fuentes;
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => {
                let fin = hasta.map_or(v.libro.hojas.len(), |h| (h.0 + 1).min(v.libro.hojas.len()));
                for k in desde.0..fin {
                    let h = v.libro.hojas[k].clone();
                    let f0 = if k == desde.0 { (desde.1 >> 16) as u32 } else { 0 };
                    for fi in f0..=h.usadas.0 {
                        for c in h.fila(fi) {
                            if c.formula || !matches!(c.tipo, Tipo::Compartido | Tipo::Propio) {
                                continue;
                            }
                            let clave = (k, (fi as usize) << 16 | c.col as usize, 0);
                            if clave.0 == desde.0 && clave.1 < desde.1 {
                                continue;
                            }
                            if hasta.is_some_and(|h| (clave.0, clave.1) > (h.0, h.1)) {
                                return Ok(None);
                            }
                            let s = v.libro.crudo(&h, c);
                            if !s.chars().any(char::is_alphabetic) {
                                continue;
                            }
                            let (m, completa) = campos.revisar(s).ok_or(())?;
                            if !completa {
                                return Err(());
                            }
                            if let Some(&(a, b)) = m.iter().find(|x| dentro((clave.0, clave.1, x.0 as usize))) {
                                let w = s[a as usize..b as usize].to_string();
                                return Ok(Some((Donde::Celda { hoja: k, f: fi, c: c.col as u32, a: a as usize, b: b as usize }, w, campos.codigo())));
                            }
                        }
                    }
                }
                Ok(None)
            }
            Some(Vista::Laminas(v)) => {
                let fin = hasta.map_or(v.num(), |h| (h.0 + 1).min(v.num()));
                for i in desde.0..fin {
                    let Some(g) = v.pagina(i, f) else { continue };
                    let Some(l) = v.erratas.de_pagina(i, &g) else { return Ok(None) };
                    let hallada = l.iter().find(|e| dentro((i, e.a.0, e.a.1))).cloned();
                    if !v.erratas.completa(i, &g) {
                        return Err(());
                    }
                    if let Some(e) = hallada {
                        let (w, idioma) = (e.palabra.clone(), e.idioma.clone());
                        return Ok(Some((Donde::Diapo { i, errata: e, pos: None }, w, idioma)));
                    }
                    let s = v.notas_de(i);
                    if s.chars().any(char::is_alphabetic) {
                        let (m, completa) = campos.revisar(&s).ok_or(())?;
                        if !completa {
                            return Err(());
                        }
                        if let Some(&(a, b)) = m.iter().find(|x| dentro((i, NOTAS, x.0 as usize))) {
                            let w = s[a as usize..b as usize].to_string();
                            return Ok(Some((Donde::Notas { i, a: a as usize, b: b as usize }, w, campos.codigo())));
                        }
                    }
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }
    /// Shows the word chosen: its cell, its text or its notes.
    pub(super) fn elegir_otra(&mut self, donde: Donde) -> Donde {
        match donde {
            Donde::Celda { hoja, f, c, .. } => {
                if let Some(v) = self.vista_hoja() {
                    if v.idx != hoja {
                        v.ir_a_hoja(hoja);
                    }
                    v.ir_a_celda(f, c);
                }
                donde
            }
            Donde::Diapo { i, errata, .. } => {
                let _ = self.preparar_laminas();
                let Some((v, f)) = self.laminas_y_fuentes() else { return Donde::Diapo { i, errata, pos: None } };
                if v.actual != i && v.ir(i).is_err() {
                    return Donde::Diapo { i, errata, pos: None };
                }
                let pos = v.ubicar(&errata, f);
                if let Some((id, _, a, b)) = pos {
                    v.escribir_en(id, Some(a), b);
                    if let Some(t) = &mut v.texto {
                        (t.ancla, t.cur) = (a, b);
                    }
                }
                Donde::Diapo { i, errata, pos }
            }
            Donde::Notas { i, a, b } => {
                let _ = self.preparar_laminas();
                if let Some(v) = self.laminas() {
                    if (v.actual == i || v.ir(i).is_ok()) && v.notas_campo.is_none() {
                        v.dejar_texto();
                        v.sel.clear();
                        v.notas_campo = Some(Campo::nuevo(&v.notas_de(i)));
                    }
                    if let Some(c) = &mut v.notas_campo {
                        c.poner(a, false);
                        c.poner(b, true);
                    }
                }
                Donde::Notas { i, a, b }
            }
            d => d,
        }
    }
    /// The word of the panel is still what is chosen.
    pub(super) fn elegida_otra(&mut self, donde: &Donde) -> bool {
        match (donde, self.pestanas.get(self.actual)) {
            (Donde::Celda { hoja, f, c, .. }, Some(p)) => {
                let Vista::Hoja(v) = &p.vista else { return false };
                p.celda.is_none() && v.idx == *hoja && v.seleccion().is_some_and(|s| s.1 == (*f, *c))
            }
            (Donde::Diapo { i, pos: Some((id, _, a, b)), .. }, Some(p)) => {
                let Vista::Laminas(v) = &p.vista else { return false };
                v.actual == *i && v.texto.as_ref().is_some_and(|t| t.forma == *id && t.ancla == *a && t.cur == *b)
            }
            (Donde::Notas { i, a, b }, Some(p)) => {
                let Vista::Laminas(v) = &p.vista else { return false };
                v.actual == *i && v.notas_campo.as_ref().is_some_and(|c| c.rango() == (*a, *b))
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::super::pruebas::Banco;
    use super::*;

    fn banco() -> Banco {
        let b = Banco::nuevo();
        b.app.orto.rev.lock().unwrap().con_diccionario("es-ES", crate::vista_word::ortografia::pruebas::diccionario());
        b
    }
    fn esperar_sug(b: &mut Banco) {
        while b.app.orto.palabra.as_ref().is_some_and(|p| p.sug.is_none()) {
            b.esperar_evento();
        }
    }
    fn palabra(b: &Banco) -> Option<&str> {
        b.app.orto.palabra.as_ref().map(|p| p.palabra.as_str())
    }
    /// Chooses the suggestion `s` for the word of the menu or the panel.
    fn cambiar_por(b: &mut Banco, s: &str) {
        let i = b.app.orto.palabra.as_ref().and_then(|p| p.sug.as_ref()).and_then(|v| v.iter().position(|x| x == s)).expect("sugerencia");
        b.accion(Accion::Orto(Oo::Cambiar(i as u8)));
    }
    fn teclea(b: &mut Banco, s: &str) {
        for c in s.chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        b.pintar();
    }
    fn valor(b: &mut Banco, f: u32, c: u32) -> String {
        let v = b.app.vista_hoja().unwrap();
        let h = v.hoja().unwrap();
        h.celda(f, c).map(|x| v.libro.crudo(&h, x).to_string()).unwrap_or_default()
    }

    #[test]
    fn hoja_subraya_corrige_y_revisa() {
        let mut b = banco();
        b.accion(Accion::Nuevo);
        for s in ["uno casaa", "=\"casaa\"", "123", "hola mundo"] {
            b.app.empezar_celda(Some(s));
            b.tecla(Tecla::Intro, false);
        }
        b.pintar();
        // Only the text cell with an unknown word, not the formula.
        let vistos = b.app.vista_hoja().unwrap().orto.vistos.borrow().clone();
        assert_eq!(vistos.iter().map(|v| (v.fila, v.col, v.a, v.b)).collect::<Vec<_>>(), [(0, 0, 4, 9)]);
        let c = vistos[0].caja;
        b.app.pulsar_derecho(c[0] + c[2] / 2., c[1] + c[3] / 2.);
        esperar_sug(&mut b);
        assert_eq!(palabra(&b), Some("casaa"));
        cambiar_por(&mut b, "casa");
        assert_eq!(valor(&mut b, 0, 0), "uno casa");
        b.tecla(Tecla::Letra('z'), true);
        assert_eq!(valor(&mut b, 0, 0), "uno casaa");
        // F7 from a cell below goes round to the top.
        b.app.vista_hoja().unwrap().ir_a_celda(6, 0);
        b.tecla(Tecla::F7, false);
        esperar_sug(&mut b);
        assert_eq!(palabra(&b), Some("casaa"));
        assert_eq!(b.app.vista_hoja().unwrap().seleccion().map(|s| s.1), Some((0, 0)));
        b.accion(Accion::Orto(Oo::Ignorar));
        assert_eq!(b.app.orto.panel.as_ref().and_then(|p| p.mensaje), Some(TERMINADO));
        b.accion(Accion::Orto(Oo::Cerrar));
        // The cell being edited: not the word still being typed.
        b.app.vista_hoja().unwrap().ir_a_celda(8, 0);
        b.app.empezar_celda(Some("c"));
        teclea(&mut b, "amion dos camion");
        assert_eq!(b.app.orto.vistos.iter().map(|v| v.2.as_str()).collect::<Vec<_>>(), ["camion"]);
        let c = b.app.orto.vistos[0].0;
        b.app.pulsar_derecho(c[0] + c[2] / 2., c[1] + c[3] / 2.);
        esperar_sug(&mut b);
        cambiar_por(&mut b, "camión");
        assert_eq!(b.app.pestanas[b.app.actual].celda.as_ref().map(|c| c.campo.texto.as_str()), Some("camión dos camion"));
    }

    #[test]
    fn diapositivas_y_notas() {
        let mut b = banco();
        b.app.nueva_presentacion();
        b.app.preparar_laminas().unwrap();
        b.pintar();
        let v = b.app.laminas().unwrap();
        let f = v.formas()[0].clone();
        let c = v.a_pantalla(Some(&f), (f.caja[0] + f.caja[2] / 2., f.caja[1] + f.caja[3] / 2.));
        b.clic(c.0, c.1);
        teclea(&mut b, "uno casaa dos");
        b.tecla(Tecla::Esc, false);
        b.pintar();
        // Right click on the underlined word.
        let (v, fu) = b.app.laminas_y_fuentes().unwrap();
        let pag = v.pagina_editada(fu).unwrap();
        let e = v.erratas.de_pagina(0, &pag).unwrap().to_vec();
        assert_eq!(e.iter().map(|e| e.palabra.as_str()).collect::<Vec<_>>(), ["casaa"]);
        let (q, x0, x1) = tramos_errata(&pag, &e[0])[0];
        let p = v.a_pantalla(None, ((x0 + x1) / 2., pag.textos[q].y + pag.textos[q].h / 2.));
        b.app.pulsar_derecho(p.0, p.1);
        esperar_sug(&mut b);
        assert_eq!(palabra(&b), Some("casaa"));
        cambiar_por(&mut b, "casa");
        let texto = |b: &mut Banco| {
            let v = b.app.laminas().unwrap();
            let cuerpo = v.forma(f.id).and_then(|f| f.texto.as_ref()).map(|t| t.cuerpo).unwrap();
            v.editor.as_mut().unwrap().logico(0, cuerpo, 0)
        };
        assert_eq!(texto(&mut b), "uno casa dos");
        b.tecla(Tecla::Letra('z'), true);
        assert_eq!(texto(&mut b), "uno casaa dos");
        b.tecla(Tecla::Esc, false);
        // Speaker notes, underlined while written.
        let n = b.app.laminas().unwrap().sitio.notas;
        b.clic(n[0] + 30., n[1] + 20.);
        teclea(&mut b, "camion y ");
        assert!(b.app.orto.vistos.iter().any(|v| v.2 == "camion" && matches!(v.1, Donde::Notas { i: 0, a: 0, b: 6 })));
        b.tecla(Tecla::Esc, false);
        // F7 goes through the slide text and then the notes.
        b.tecla(Tecla::F7, false);
        esperar_sug(&mut b);
        assert_eq!(palabra(&b), Some("casaa"));
        assert!(b.app.laminas().unwrap().texto.as_ref().is_some_and(|t| t.cur != t.ancla));
        b.accion(Accion::Orto(Oo::Ignorar));
        esperar_sug(&mut b);
        assert_eq!(palabra(&b), Some("camion"));
        cambiar_por(&mut b, "camión");
        assert_eq!(b.app.laminas().unwrap().notas_de(0), "camión y ");
        assert_eq!(b.app.orto.panel.as_ref().and_then(|p| p.mensaje), Some(TERMINADO));
    }
}
