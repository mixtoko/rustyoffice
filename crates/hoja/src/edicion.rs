//! Editor of an open workbook: each change is applied to the model and recorded to be saved.
use crate::estilizar::{Estilizar, Hojas};
use crate::evaluar::Valor;
use crate::recalculo::{completar, Foto, Grafo, GrafoEnCurso, Pos};
use crate::volcar::{self, Cambios, CONTENIDO, ESTILO, VALOR};
use crate::{csv, entrada, funciones, Celda, Error, Fila, Formula, Hoja, Libro, Rango, Tipo, MAX_COLS, MAX_FILAS};
use ooxml::Paquete;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// What a cell holds, without its format.
#[derive(Clone, Debug, PartialEq)]
pub struct Contenido {
    pub valor: Valor,
    /// Shared string, which may have letters in several formats.
    pub(crate) compartido: Option<u64>,
    /// In English and without the equals sign.
    pub formula: Option<String>,
}
impl Contenido {
    pub fn vacio() -> Contenido {
        Contenido { valor: Valor::Vacio, compartido: None, formula: None }
    }
    pub fn de(v: Valor) -> Contenido {
        Contenido { valor: v, compartido: None, formula: None }
    }
}

struct Estado {
    libro: Libro,
    partes: Vec<String>,
    paquete: ooxml::Cambios,
    k: Vec<Cambios>,
    estilos: Option<Hojas>,
}
enum Que {
    Celdas(Vec<Foto>),
    Todo(Box<Estado>),
}
struct Paso {
    antes: u64,
    despues: u64,
    que: Que,
    /// Sheet and cells to show.
    foco: (usize, Rango),
    peso: usize,
}

pub struct Editor {
    pub(crate) paquete: Paquete,
    csv: Option<csv::Origen>,
    pub(crate) partes: Vec<String>,
    pub(crate) parte_libro: String,
    pub(crate) k: Vec<Cambios>,
    estilos: Option<Hojas>,
    pub(crate) grafo: Option<Grafo>,
    /// The graph being built in another thread since the workbook was read.
    en_curso: Option<GrafoEnCurso>,
    hechos: Vec<Paso>,
    deshechos: Vec<Paso>,
    id: u64,
    sig: u64,
    guardado: u64,
    /// Excel has to be asked to compute on opening.
    pub(crate) calcular: bool,
}

/// Maximum memory for undo.
const MAX_PESO: usize = 256 << 20;
pub const MAX_CELDAS: u64 = 1_000_000;
pub(crate) type R<T> = Result<T, String>;
pub(crate) fn err(e: Error) -> String {
    e.to_string()
}

/// Copied cells, to paste them with their format and their formulas.
#[derive(Clone, Debug)]
pub struct Copiado {
    /// The same that was put on the clipboard.
    pub texto: String,
    pub cortar: bool,
    pub(crate) hoja: usize,
    pub(crate) rango: Rango,
    /// What was copied, to highlight it.
    pub marca: Rango,
    /// Position, style, content and the result if it is a formula.
    pub(crate) celdas: Vec<(u32, u32, u16, Contenido, Valor)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Eje2 {
    Filas,
    Columnas,
}

impl Editor {
    pub fn nuevo(bytes: Vec<u8>, es_csv: bool) -> Result<Editor, Error> {
        if es_csv {
            let mut e = Self::con(Paquete::nuevo(&[]), vec![String::new()], String::new());
            e.csv = Some(csv::Origen::nuevo(bytes));
            return Ok(e);
        }
        Self::de_paquete(Paquete::de_bytes(bytes)?)
    }
    pub fn de_paquete(mut q: Paquete) -> Result<Editor, Error> {
        let parte = q.principal()?;
        let partes = crate::lector::partes(&mut q, &parte)?;
        Ok(Self::con(q, partes, parte))
    }
    fn con(paquete: Paquete, partes: Vec<String>, parte_libro: String) -> Editor {
        let k = vec![Cambios::default(); partes.len()];
        Editor { paquete, csv: None, partes, parte_libro, k, estilos: None, grafo: None, en_curso: None, hechos: vec![], deshechos: vec![], id: 0, sig: 1, guardado: 0, calcular: false }
    }
    pub fn es_csv(&self) -> bool {
        self.csv.is_some()
    }
    pub fn cambiado(&self) -> bool {
        self.id != self.guardado
    }
    /// Number of the current state, to know later whether it has changed.
    pub fn version(&self) -> u64 {
        self.id
    }
    pub fn marcar_guardado(&mut self) {
        self.guardado = self.id;
    }
    /// It stays with unsaved changes even if it has not been edited (a recovered workbook).
    pub fn sin_guardar(&mut self) {
        self.guardado = u64::MAX;
    }
    /// Takes the graph `recalculo::preparar` started when the workbook was read.
    pub fn recibir_grafo(&mut self, g: Option<GrafoEnCurso>) {
        if self.grafo.is_none() {
            self.en_curso = g;
        }
    }
    /// Waits for the graph being built, if any, and keeps it if it still fits the workbook.
    /// Before any change: until then the thread holds a copy of the sheets.
    pub(crate) fn esperar_grafo(&mut self, l: &Libro) {
        if let Some(e) = self.en_curso.take() {
            let g = e.recoger(l);
            if self.grafo.is_none() {
                self.grafo = g;
            }
        }
    }
    /// The graph, ready or built now, taken out to be used and put back.
    pub(crate) fn tomar_grafo(&mut self, l: &Libro) -> Grafo {
        self.esperar_grafo(l);
        self.grafo.take().unwrap_or_else(|| Grafo::nuevo(l))
    }
    /// The workbook is replaced: the graph no longer fits.
    pub(crate) fn olvidar_grafo(&mut self) {
        if let Some(e) = self.en_curso.take() {
            e.descartar();
        }
        self.grafo = None;
    }
    pub fn puede(&self) -> (bool, bool) {
        (!self.hechos.is_empty(), !self.deshechos.is_empty())
    }
    fn apuntar(&mut self, que: Que, foco: (usize, Rango)) {
        let peso = match &que {
            Que::Celdas(v) => v.len() * std::mem::size_of::<Foto>() + 100,
            Que::Todo(e) => e.libro.hojas.iter().map(|h| h.celdas.len() * 16 + h.textos.len() + h.formulas.len() * 40).sum::<usize>() + 1000,
        };
        self.hechos.push(Paso { antes: self.id, despues: self.sig, que, foco, peso });
        self.deshechos.clear();
        self.id = self.sig;
        self.sig += 1;
        let mut total: usize = self.hechos.iter().map(|p| p.peso).sum();
        while self.hechos.len() > 1 && (total > MAX_PESO || self.hechos.len() > 500) {
            total -= self.hechos.remove(0).peso;
        }
    }
    fn estado(&self, l: &Libro) -> Estado {
        Estado { libro: l.clone(), partes: self.partes.clone(), paquete: self.paquete.cambios.clone(), k: self.k.clone(), estilos: self.estilos.clone() }
    }
    fn poner_estado(&mut self, l: &mut Libro, e: Estado) {
        *l = e.libro;
        self.partes = e.partes;
        self.paquete.cambios = e.paquete;
        self.k = e.k;
        self.estilos = e.estilos;
        self.olvidar_grafo();
        self.calcular = true;
    }
    /// A change that is not only cells: the whole state is saved to undo it. If it fails, nothing is left half done.
    pub(crate) fn entero<T>(&mut self, l: &mut Libro, foco: (usize, Rango), f: impl FnOnce(&mut Editor, &mut Libro) -> R<T>) -> R<T> {
        let antes = self.estado(l);
        match f(self, l) {
            Ok(x) => {
                self.apuntar(Que::Todo(Box::new(antes)), foco);
                Ok(x)
            }
            Err(e) => {
                self.poner_estado(l, antes);
                Err(e)
            }
        }
    }
    /// Undoes the last step without leaving it for redo: what should not have been done.
    pub fn anular(&mut self, l: &mut Libro) -> Option<(usize, Rango)> {
        let r = self.deshacer(l, false);
        self.deshechos.pop();
        r
    }
    /// Performs several operations without leaving a step for each one.
    pub(crate) fn sin_apuntar<T>(&mut self, f: impl FnOnce(&mut Editor) -> T) -> T {
        let (hechos, id) = (std::mem::take(&mut self.hechos), self.id);
        let r = f(self);
        (self.hechos, self.id) = (hechos, id);
        r
    }
    /// Undoes or redoes. Returns where to look.
    pub fn deshacer(&mut self, l: &mut Libro, rehacer: bool) -> Option<(usize, Rango)> {
        let mut p = if rehacer { self.deshechos.pop()? } else { self.hechos.pop()? };
        p.que = match p.que {
            Que::Celdas(v) => {
                let ahora: Vec<Foto> = v.iter().map(|f| l.hojas[f.pos.0].foto(f.pos)).collect();
                self.restaurar(l, v);
                Que::Celdas(ahora)
            }
            Que::Todo(e) => {
                let ahora = self.estado(l);
                self.poner_estado(l, *e);
                Que::Todo(Box::new(ahora))
            }
        };
        self.id = if rehacer { p.despues } else { p.antes };
        let foco = p.foco;
        if rehacer { self.hechos.push(p) } else { self.deshechos.push(p) }
        Some(foco)
    }
    fn restaurar(&mut self, l: &mut Libro, v: Vec<Foto>) {
        self.esperar_grafo(l);
        let mut por: BTreeMap<usize, Vec<Foto>> = BTreeMap::new();
        v.into_iter().for_each(|f| por.entry(f.pos.0).or_default().push(f));
        for (i, v) in por {
            for f in &v {
                *self.k[i].celdas.entry((f.pos.1, f.pos.2)).or_default() |= CONTENIDO | ESTILO;
            }
            let h = Arc::make_mut(&mut l.hojas[i]);
            let eran: Vec<Pos> = v.iter().filter(|f| f.formula.is_some() || h.foto(f.pos).formula.is_some()).map(|f| f.pos).collect();
            for f in &v {
                if f.sin_valor { h.sin_valor.insert((f.pos.1, f.pos.2)) } else { h.sin_valor.remove(&(f.pos.1, f.pos.2)) };
            }
            h.poner_muchas(v.into_iter().map(|f| (f.pos.1, f.pos.2, f.celda, f.formula)).collect());
            if let Some(g) = &mut self.grafo {
                eran.iter().for_each(|p| g.cambiar(l, *p));
            }
            Arc::make_mut(&mut l.hojas[i]).olvidar();
        }
        self.calcular = true;
    }

    /// Changes contents and styles, computes whatever depends on them and records it as a single step.
    pub(crate) fn cambiar(&mut self, l: &mut Libro, i: usize, v: Vec<(u32, u32, Option<Contenido>, Option<u16>)>, foco: Rango) -> R<()> {
        let fotos = self.cambiar_sin_apuntar(l, vec![(i, v)])?;
        if !fotos.is_empty() {
            self.apuntar(Que::Celdas(fotos), (i, foco));
        }
        Ok(())
    }
    #[allow(clippy::type_complexity)]
    pub(crate) fn cambiar_sin_apuntar(&mut self, l: &mut Libro, todo: Vec<(usize, Vec<(u32, u32, Option<Contenido>, Option<u16>)>)>) -> R<Vec<Foto>> {
        self.esperar_grafo(l);
        for (i, v) in &todo {
            self.permitido(l, *i, v.iter().map(|x| (x.0, x.1, x.2.is_some())))?;
        }
        if self.grafo.is_none() && l.hojas.iter().any(|h| !h.formulas.is_empty()) && todo.iter().any(|t| t.1.iter().any(|x| x.2.is_some())) {
            self.grafo = Some(Grafo::nuevo(l));
        }
        let mut fotos: Vec<Foto> = vec![];
        let (mut cambiadas, mut formulas): (Vec<Pos>, Vec<Pos>) = (vec![], vec![]);
        for (i, v) in todo {
            let h = Arc::make_mut(&mut l.hojas[i]);
            let mut nuevas = Vec::with_capacity(v.len());
            for (f, c, x, e) in v {
                let p = (i, f, c);
                let foto = h.foto(p);
                let estilo = e.unwrap_or_else(|| h.estilo(f, c));
                let mut q = if foto.celda.map_or(estilo != 0, |k| k.estilo != estilo) { ESTILO } else { 0 };
                let (celda, formula) = match x {
                    None => (foto.celda.map(|k| Celda { estilo, ..k }), foto.formula.clone()),
                    Some(x) => {
                        q |= CONTENIDO;
                        cambiadas.push(p);
                        h.sin_valor.remove(&(f, c));
                        if x.formula.is_some() {
                            formulas.push(p);
                            h.sin_valor.insert((f, c));
                        }
                        if x.formula.is_some() || foto.formula.is_some() {
                            self.calcular = true;
                        }
                        let (tipo, dato) = match (&x.formula, x.compartido, x.valor) {
                            (Some(t), ..) => (Tipo::Propio, h.guardar_texto(&format!("={}", funciones::a_espanol(t)))),
                            (_, Some(d), _) => (Tipo::Compartido, d),
                            (_, _, Valor::Num(n)) => (Tipo::Num, n.to_bits()),
                            (_, _, Valor::Log(b)) => (Tipo::Logico, b as u64),
                            (_, _, Valor::Error(e)) => (Tipo::Error, e as u64),
                            (_, _, Valor::Vacio) => (Tipo::Vacia, 0),
                            (_, _, Valor::Txt(t)) => (Tipo::Propio, h.guardar_texto(&t)),
                        };
                        (Some(Celda { dato, col: c as u16, estilo, tipo, formula: x.formula.is_some() }), x.formula.map(|t| Formula::Propia(t.into())))
                    }
                };
                let celda = celda.or((estilo != 0).then_some(Celda { dato: 0, col: c as u16, estilo, tipo: Tipo::Vacia, formula: false })).filter(|k| k.tipo != Tipo::Vacia || k.estilo != 0 || k.formula);
                *self.k[i].celdas.entry((f, c)).or_default() |= q;
                fotos.push(foto);
                nuevas.push((f, c, celda, formula));
            }
            h.poner_muchas(nuevas);
            h.olvidar();
        }
        if let Some(g) = &mut self.grafo {
            let vistas: std::collections::HashSet<Pos> = formulas.iter().copied().collect();
            for p in fotos.iter().filter(|f| f.formula.is_some()).map(|f| f.pos).filter(|p| !vistas.contains(p)).chain(formulas.iter().copied()) {
                g.cambiar(l, p);
            }
        } else if !formulas.is_empty() {
            self.grafo = Some(Grafo::nuevo(l));
        }
        // The same for whoever depends on them.
        let mut que = self.grafo.as_ref().map(|g| g.afectadas(l, &cambiadas)).unwrap_or_default();
        que.extend(formulas);
        que.sort_unstable();
        que.dedup();
        self.recalcular(l, &que, &mut fotos);
        Ok(fotos)
    }
    /// Computes and records for saving whatever changes.
    pub(crate) fn recalcular(&mut self, l: &mut Libro, que: &[Pos], fotos: &mut Vec<Foto>) {
        if que.is_empty() {
            return;
        }
        let ya: std::collections::HashSet<Pos> = fotos.iter().map(|f| f.pos).collect();
        for f in completar(l, que) {
            *self.k[f.pos.0].celdas.entry((f.pos.1, f.pos.2)).or_default() |= VALOR;
            if !ya.contains(&f.pos) {
                fotos.push(f);
            }
        }
        // Those still without a result are also saved without one.
        for p in que.iter().filter(|p| l.hojas[p.0].sin_valor.contains(&(p.1, p.2))) {
            *self.k[p.0].celdas.entry((p.1, p.2)).or_default() |= VALOR;
        }
        for i in que.iter().map(|p| p.0).collect::<std::collections::BTreeSet<_>>() {
            Arc::make_mut(&mut l.hojas[i]).olvidar();
        }
        self.calcular = true;
    }
    fn permitido(&self, l: &Libro, i: usize, v: impl Iterator<Item = (u32, u32, bool)>) -> R<()> {
        let h = &l.hojas[i];
        for (f, c, contenido) in v {
            if f >= MAX_FILAS || c >= MAX_COLS {
                return Err("No cabe en la hoja".into());
            }
            if h.protegida && !l.estilos.estilo(h.estilo(f, c)).libre {
                return Err("La hoja está protegida: estas celdas no se pueden cambiar".into());
            }
            if contenido {
                if h.matrices.iter().any(|g| g.contiene(f, c)) {
                    return Err("Esta celda es parte de una fórmula matricial y no se puede cambiar aquí".into());
                }
                if h.dinamicas.iter().any(|g| g.contiene(f, c)) {
                    return Err("Las tablas dinámicas no se pueden cambiar aquí".into());
                }
                if h.tablas.iter().any(|t| t.cabecera && f == t.rango.f0 && t.rango.contiene(f, c)) {
                    return Err("Es la cabecera de una tabla: para cambiarla usa «Ver con LibreOffice» o Excel".into());
                }
            }
        }
        Ok(())
    }

    /// Understands what the user typed. Also returns the format that suits it.
    fn leer(&self, l: &Libro, i: usize, f: u32, c: u32, t: &str) -> R<(Contenido, Option<&'static str>)> {
        if t.chars().take(32_768).count() > 32_767 {
            return Err("Una celda admite como mucho 32.767 caracteres".into());
        }
        let txt = |t: &str| Ok((Contenido::de(Valor::Txt(t.replace("\r\n", "\n").replace('\r', "\n"))), None));
        if t.is_empty() {
            return Ok((Contenido::vacio(), None));
        }
        if self.csv.is_some() {
            return txt(t);
        }
        let fmt = l.estilos.formato(l.hojas[i].estilo(f, c));
        if fmt.es_texto() {
            return txt(t);
        }
        if let Some(r) = t.strip_prefix('\'') {
            return txt(r);
        }
        if t.starts_with('=') && t.len() > 1 {
            let x = funciones::a_ingles(t)?;
            let fecha = funciones::da_fecha(&x);
            return Ok((Contenido { valor: Valor::Vacio, compartido: None, formula: Some(x) }, fecha.filter(|_| fmt.es_general())));
        }
        let s = t.trim();
        let cv = ooxml::regional::actual();
        for (n, b) in [(cv.verdadero, true), (cv.falso, false)] {
            if s.eq_ignore_ascii_case(n) {
                return Ok((Contenido::de(Valor::Log(b)), None));
            }
        }
        if let Some(e) = crate::ERRORES.iter().position(|e| e.1.eq_ignore_ascii_case(s) || e.0.eq_ignore_ascii_case(s)) {
            return Ok((Contenido::de(Valor::Error(e as u8)), None));
        }
        // In a percentage cell, «5» is 5 %.
        if let Some((v, k)) = entrada::numero(s, crate::evaluar::hoy(l.f1904), l.f1904) {
            use entrada::Clase::*;
            let cod = match k {
                Numero => "",
                Porcentaje(0) => "0%",
                Porcentaje(_) => "0.00%",
                Moneda(0, '€') => "#,##0\\ \"€\"",
                Moneda(_, '€') => "#,##0.00\\ \"€\"",
                Moneda(0, '£') => "\"£\"#,##0",
                Moneda(_, '£') => "\"£\"#,##0.00",
                Moneda(0, _) => "\"$\"#,##0",
                Moneda(_, _) => "\"$\"#,##0.00",
                Miles(0) => "#,##0",
                Miles(_) => "#,##0.00",
                Fecha => "dd/mm/yyyy",
                DiaMes => "d-mmm",
                MesAnio => "mmm-yy",
                Hora(false) => "h:mm",
                Hora(true) => "h:mm:ss",
                FechaHora => "dd/mm/yyyy h:mm",
            };
            let v = if k == Numero && fmt.es_porcentaje() { v / 100. } else { v };
            return Ok((Contenido::de(Valor::Num(v)), (!cod.is_empty() && fmt.es_general()).then_some(cod)));
        }
        txt(t)
    }
    /// Writes texts as if the user typed them.
    pub fn escribir(&mut self, l: &mut Libro, i: usize, v: Vec<(u32, u32, String)>) -> R<()> {
        if v.len() as u64 > MAX_CELDAS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let Some(foco) = caja(v.iter().map(|x| (x.0, x.1))) else { return Ok(()) };
        let mut r = vec![];
        for (f, c, t) in v {
            let (x, fmt) = self.leer(l, i, f, c, &t)?;
            let mut e = fmt.map(|k| self.derivar(l, l.hojas[i].estilo(f, c), &Estilizar::Formato(k.into()))).transpose()?;
            if self.csv.is_some() {
                e = Some(csv::es_numero(&t) as u16);
            }
            r.push((f, c, Some(x), e));
        }
        let filas: Vec<u32> = r.iter().map(|x| x.0).collect();
        self.cambiar(l, i, r, foco)?;
        self.altos(l, i, filas);
        Ok(())
    }
    pub fn borrar(&mut self, l: &mut Libro, i: usize, r: Rango) -> R<()> {
        let h = &l.hojas[i];
        let v: Vec<_> = h.en_rango(r).filter(|(f, c)| (c.tipo != Tipo::Vacia || c.formula) && !h.filtrada(*f)).map(|(f, c)| (f, c.col as u32, Some(Contenido::vacio()), None)).collect();
        self.cambiar(l, i, v, r)
    }
    pub(crate) fn contenido(l: &Libro, i: usize, f: u32, c: u32) -> Contenido {
        let h = &l.hojas[i];
        let Some(x) = h.celda(f, c) else { return Contenido::vacio() };
        Contenido {
            valor: if x.formula { Valor::Vacio } else { crate::evaluar::valor_celda(l, h, f, c) },
            compartido: (x.tipo == Tipo::Compartido && !x.formula).then_some(x.dato),
            formula: if x.formula { h.formula(f, c) } else { None },
        }
    }

    // ---------- Copy, paste and fill ----------

    pub fn copiar(l: &Libro, i: usize, r: Rango, texto: String, cortar: bool) -> Copiado {
        let h = &l.hojas[i];
        if !cortar && h.hay_filtradas(r.f0, r.f1) {
            // Only what is visible, together.
            let vista: HashMap<u32, u32> = (r.f0..=r.f1.min(h.usadas.0)).filter(|f| !h.filtrada(*f)).zip(0..).collect();
            let celdas = h
                .en_rango(r)
                .filter_map(|(f, c)| Some((f, *vista.get(&f)?, c)))
                .take(MAX_CELDAS as usize)
                .map(|(f, k, c)| {
                    let mut x = Self::contenido(l, i, f, c.col as u32);
                    x.formula = x.formula.map(|t| funciones::desplazar(&t, (r.f0 + k) as i64 - f as i64, 0));
                    (k, c.col as u32 - r.c0, c.estilo, x, crate::evaluar::valor_celda(l, h, f, c.col as u32))
                })
                .collect();
            let n = (vista.len() as u32).max(1);
            return Copiado { texto, cortar, hoja: i, rango: Rango { f1: r.f0 + n - 1, ..r }, marca: r, celdas };
        }
        let celdas = l.hojas[i].en_rango(r).take(MAX_CELDAS as usize).map(|(f, c)| (f - r.f0, c.col as u32 - r.c0, c.estilo, Self::contenido(l, i, f, c.col as u32), crate::evaluar::valor_celda(l, &l.hojas[i], f, c.col as u32))).collect();
        Copiado { texto, cortar, hoja: i, rango: r, marca: r, celdas }
    }
    /// Pastes what was copied with formulas and formats. Returns the cells written.
    pub fn pegar(&mut self, l: &mut Libro, i: usize, en: Rango, que: &Copiado, valores: bool) -> R<Rango> {
        let o = que.rango;
        let entera = (o.f1 - o.f0 == MAX_FILAS - 1, o.c1 - o.c0 == MAX_COLS - 1);
        let h = &l.hojas[que.hoja.min(l.hojas.len() - 1)];
        let (al, an) = (
            if entera.0 { h.usadas.0.max(1) } else { o.f1 - o.f0 + 1 },
            if entera.1 { h.usadas.1.max(1) } else { o.c1 - o.c0 + 1 },
        );
        // A target that is a multiple of what was copied is filled entirely.
        let veces = |a: u32, b: u32, n: u32| if !que.cortar && (b - a + 1).is_multiple_of(n) && b - a < 100_000 { (b - a + 1) / n } else { 1 };
        let (vf, vc) = (veces(en.f0, en.f1, al), veces(en.c0, en.c1, an));
        let total = al as u64 * an as u64 * vf as u64 * vc as u64;
        if total > MAX_CELDAS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let fin = (en.f0 as u64 + al as u64 * vf as u64 - 1, en.c0 as u64 + an as u64 * vc as u64 - 1);
        if fin.0 >= MAX_FILAS as u64 || fin.1 >= MAX_COLS as u64 {
            return Err("No cabe en la hoja".into());
        }
        let dest = Rango { f0: en.f0, c0: en.c0, f1: fin.0 as u32, c1: fin.1 as u32 };
        let de: HashMap<(u32, u32), (u16, &Contenido, &Valor)> = que.celdas.iter().map(|c| ((c.0, c.1), (c.2, &c.3, &c.4))).collect();
        let mut v = Vec::with_capacity(total as usize);
        for f in dest.f0..=dest.f1 {
            for c in dest.c0..=dest.c1 {
                let k = ((f - dest.f0) % al, (c - dest.c0) % an);
                let (e, mut x, valor) = match de.get(&k) {
                    Some((e, x, v)) => (*e, (*x).clone(), (*v).clone()),
                    None => (0, Contenido::vacio(), Valor::Vacio),
                };
                if !que.cortar {
                    let (df, dc) = (f as i64 - (o.f0 + k.0) as i64, c as i64 - (o.c0 + k.1) as i64);
                    x.formula = x.formula.map(|t| funciones::desplazar(&t, df, dc));
                }
                if valores && x.formula.is_some() {
                    x = Contenido::de(valor);
                }
                v.push((f, c, Some(x), (!valores).then_some(e)));
            }
        }
        if !que.cortar {
            self.cambiar(l, i, v, dest)?;
            self.altos(l, i, (dest.f0..=dest.f1).collect());
            return Ok(dest);
        }
        // Move: the formulas that used those cells follow them to their new place.
        let (df, dc) = (dest.f0 as i64 - o.f0 as i64, dest.c0 as i64 - o.c0 as i64);
        let nombre = l.hojas[que.hoja].nombre.clone();
        let mut todo: Vec<(usize, Vec<_>)> = vec![];
        for (j, h) in l.hojas.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                let (f, c) = (*f, *c as u32);
                if j == que.hoja && o.contiene(f, c) || j == i && dest.contiene(f, c) {
                    continue;
                }
                let Some(n) = h.formula(f, c).and_then(|t| crate::estructura::mover_refs(&t, j == que.hoja, &nombre, o, df, dc)) else { continue };
                if que.hoja != i {
                    return Err("Hay fórmulas que usan estas celdas: no se pueden mover a otra hoja".into());
                }
                let x = Contenido { valor: Valor::Vacio, compartido: None, formula: Some(n) };
                match todo.last_mut().filter(|t| t.0 == j) {
                    Some(t) => t.1.push((f, c, Some(x), None)),
                    None => todo.push((j, vec![(f, c, Some(x), None)])),
                }
            }
        }
        for x in &mut v {
            if let Some(t) = x.2.as_ref().and_then(|x| x.formula.clone()) {
                if que.hoja != i && crate::estructura::mover_refs(&t, true, &nombre, Rango { f0: 0, c0: 0, f1: MAX_FILAS - 1, c1: MAX_COLS - 1 }, 0, 0).is_some() {
                    return Err("Estas fórmulas usan celdas de su hoja: cópialas en vez de moverlas".into());
                }
                let n = crate::estructura::mover_refs(&t, true, &nombre, o, df, dc).unwrap_or(t);
                x.2 = Some(Contenido { formula: Some(n), ..Contenido::vacio() });
            }
        }
        let origen: Vec<_> = l.hojas[que.hoja].en_rango(o).filter(|(f, c)| !(que.hoja == i && dest.contiene(*f, c.col as u32))).map(|(f, c)| (f, c.col as u32, Some(Contenido::vacio()), Some(0))).collect();
        todo.push((que.hoja, origen));
        todo.push((i, v));
        let op = crate::estructura::Op::Llevar { de: o, df, dc };
        if (df, dc) != (0, 0) || que.hoja != i {
            if self.lo_usan(l, que.hoja, &op)? {
                if que.hoja != i {
                    return Err("Hay nombres, gráficos o reglas que usan estas celdas: no se pueden mover a otra hoja".into());
                }
                self.entero(l, (i, dest), |s, l| {
                    s.cambiar_sin_apuntar(l, todo)?;
                    s.llevar(l, i, &op, dest)
                })?;
                return Ok(dest);
            }
        }
        let fotos = self.cambiar_sin_apuntar(l, todo)?;
        // A cell can come up twice: its first snapshot wins.
        let mut vistas = std::collections::HashSet::new();
        let fotos: Vec<Foto> = fotos.into_iter().filter(|f| vistas.insert(f.pos)).collect();
        self.apuntar(Que::Celdas(fotos), (i, dest));
        Ok(dest)
    }
    /// Text from another program: rows with tabs.
    pub fn pegar_texto(&mut self, l: &mut Libro, i: usize, en: (u32, u32), t: &str) -> R<Rango> {
        let filas = crate::csv::tabla(t, b'\t');
        let mut v = vec![];
        for (f, fila) in filas.into_iter().enumerate() {
            for (c, t) in fila.into_iter().enumerate() {
                v.push((en.0.saturating_add(f as u32), en.1.saturating_add(c as u32), if t.starts_with('=') && funciones::a_ingles(&t).is_err() { format!("'{t}") } else { t }));
            }
        }
        let r = caja(v.iter().map(|x| (x.0, x.1))).unwrap_or(Rango::una(en.0, en.1));
        self.escribir(l, i, v)?;
        Ok(r)
    }
    /// Extends a block up to `hasta`, which contains it and grows in a single direction.
    pub fn rellenar(&mut self, l: &mut Libro, i: usize, de: Rango, hasta: Rango) -> R<()> {
        let vertical = hasta.c0 == de.c0 && hasta.c1 == de.c1;
        if (hasta.f1 - hasta.f0 + 1) as u64 * (hasta.c1 - hasta.c0 + 1) as u64 > MAX_CELDAS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let (a0, a1, b0, b1) = if vertical { (de.f0, de.f1, hasta.f0, hasta.f1) } else { (de.c0, de.c1, hasta.c0, hasta.c1) };
        let n = (a1 - a0 + 1) as i64;
        let mut v = vec![];
        for x in if vertical { de.c0..=de.c1 } else { de.f0..=de.f1 } {
            let pos = |k: u32| if vertical { (k, x) } else { (x, k) };
            let origen: Vec<(Contenido, u16)> = (a0..=a1).map(|k| (Self::contenido(l, i, pos(k).0, pos(k).1), l.hojas[i].estilo(pos(k).0, pos(k).1))).collect();
            let nums: Vec<f64> = origen.iter().filter_map(|o| if let (Valor::Num(x), None) = (&o.0.valor, &o.0.formula) { Some(*x) } else { None }).collect();
            let fecha = l.estilos.formato(origen[0].1).es_fecha();
            // Two or more numbers set the step; a single date advances one day.
            let paso = if nums.len() as i64 != n {
                None
            } else if n == 1 {
                fecha.then_some(1.)
            } else {
                let d = (nums[nums.len() - 1] - nums[0]) / (n - 1) as f64;
                nums.windows(2).all(|w| ((w[1] - w[0]) - d).abs() <= 1e-9 * d.abs().max(1.)).then_some(d)
            };
            let named = crate::fill::Series::of(&origen.iter().map(|o| if let (Valor::Txt(t), None) = (&o.0.valor, &o.0.formula) { Some(t.as_str()) } else { None }).collect::<Vec<_>>());
            for k in (b0..a0).chain(a1 + 1..=b1) {
                let d = k as i64 - a0 as i64;
                let o = &origen[d.rem_euclid(n) as usize];
                let mut c = o.0.clone();
                if let Some(p) = paso {
                    let x = nums[0] + p * d as f64;
                    c = Contenido::de(Valor::Num((x * 1e12).round() / 1e12));
                } else if let Some(t) = &c.formula {
                    let m = d - d.rem_euclid(n);
                    c.formula = Some(if vertical { funciones::desplazar(t, m, 0) } else { funciones::desplazar(t, 0, m) });
                } else if let Some(s) = &named {
                    c = Contenido::de(Valor::Txt(s.at(d)));
                } else if let Valor::Txt(t) = &c.valor {
                    // «Factura 7» continues with «Factura 8».
                    let cifras = t.len() - t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                    if (1..10).contains(&cifras) && cifras < t.len() && n == 1 {
                        let (p, q) = t.split_at(t.len() - cifras);
                        let m = q.parse::<i64>().unwrap_or(0) + d;
                        if m >= 0 {
                            c = Contenido::de(Valor::Txt(format!("{p}{m:0w$}", w = if q.starts_with('0') { cifras } else { 1 })));
                        }
                    }
                }
                let (f, q) = pos(k);
                // What the filter hides is not touched.
                if !l.hojas[i].filtrada(f) {
                    v.push((f, q, Some(c), Some(o.1)));
                }
            }
        }
        self.cambiar(l, i, v, hasta)
    }
    /// Sorts the rows of the range by one column. Numbers go before texts, and empty ones at the end.
    pub fn ordenar(&mut self, l: &mut Libro, i: usize, r: Rango, col: u32, descendente: bool) -> R<()> {
        let h = &l.hojas[i];
        if h.combinadas.iter().any(|m| m.f0 <= r.f1 && m.f1 >= r.f0 && m.c0 <= r.c1 && m.c1 >= r.c0) {
            return Err("No se puede ordenar con celdas combinadas".into());
        }
        let r = Rango { f1: r.f1.min(h.usadas.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.usadas.1.max(1) - 1).max(r.c0), ..r };
        // With a filter, what is visible is sorted.
        let sitios: Vec<u32> = (r.f0..=r.f1).filter(|f| !h.filtrada(*f)).collect();
        let mut filas: Vec<(u32, Valor)> = sitios.iter().copied().map(|f| (f, crate::evaluar::valor_celda(l, h, f, col))).collect();
        let vacia = |v: &Valor| *v == Valor::Vacio;
        filas.sort_by(|a, b| {
            use std::cmp::Ordering::*;
            match (vacia(&a.1), vacia(&b.1)) {
                (true, true) => return Equal,
                (true, _) => return Greater,
                (_, true) => return Less,
                _ => {}
            }
            let o = match (&a.1, &b.1) {
                (Valor::Error(_), Valor::Error(_)) => Equal,
                (Valor::Error(_), _) => Greater,
                (_, Valor::Error(_)) => Less,
                (x, y) => crate::evaluar::comparar(x, y).unwrap_or(Equal),
            };
            if descendente { o.reverse() } else { o }
        });
        let mut v = vec![];
        for (f, (de, _)) in sitios.into_iter().zip(&filas) {
            if f == *de {
                continue;
            }
            for c in r.c0..=r.c1 {
                let mut x = Self::contenido(l, i, *de, c);
                let e = h.estilo(*de, c);
                if h.celda(*de, c).is_none() && h.celda(f, c).is_none() {
                    continue;
                }
                x.formula = x.formula.map(|t| funciones::desplazar(&t, f as i64 - *de as i64, 0));
                v.push((f, c, Some(x), Some(e)));
            }
        }
        if v.len() as u64 > MAX_CELDAS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        self.cambiar(l, i, v, r)
    }

    // ---------- Format ----------

    pub(crate) fn tabla_estilos(&mut self) -> R<&mut Hojas> {
        if self.csv.is_some() {
            return Err("Un CSV no guarda formatos: guárdalo como Excel para dárselos".into());
        }
        if self.estilos.is_none() {
            let parte = self.parte_libro.clone();
            self.estilos = Some(Hojas::abrir(&mut self.paquete, &parte).map_err(err)?);
        }
        self.estilos.as_mut().ok_or_else(String::new)
    }
    /// Style equal to `base` except for that. Creates it if it does not exist.
    pub(crate) fn derivar(&mut self, l: &mut Libro, base: u16, e: &Estilizar) -> R<u16> {
        let t = self.tabla_estilos()?;
        let n = t.derivar(base, e)?;
        if t.cambiado {
            t.cambiado = false;
            let (p, b) = (t.parte.clone(), t.arbol.escribir());
            l.estilos = Arc::new(crate::estilos::Estilos::leer(&t.arbol.raiz.a_nodo(), l.estilos.tema.clone()));
            self.paquete.poner(&p, b);
        }
        Ok(n)
    }
    /// Changes the format of a range. `que` says what to change in each cell.
    pub fn estilo(&mut self, l: &mut Libro, i: usize, r: Rango, que: &dyn Fn(u32, u32) -> Vec<Estilizar>) -> R<()> {
        self.tabla_estilos()?;
        let h = l.hojas[i].clone();
        crate::proteccion::permitido(&h, crate::proteccion::Permiso::FormatoCeldas)?;
        let mut memo: HashMap<(u16, String), u16> = HashMap::new();
        let mut nuevo = |s: &mut Editor, l: &mut Libro, base: u16, f: u32, c: u32| -> R<u16> {
            let mut e = base;
            for x in que(f, c) {
                let k = (e, format!("{x:?}"));
                e = match memo.get(&k) {
                    Some(y) => *y,
                    None => {
                        let y = s.derivar(l, e, &x)?;
                        memo.insert(k, y);
                        y
                    }
                };
            }
            Ok(e)
        };
        let (filas, cols) = (r.f1 - r.f0 == MAX_FILAS - 1, r.c1 - r.c0 == MAX_COLS - 1);
        if !filas && !cols {
            if (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 > MAX_CELDAS {
                return Err("Son demasiadas celdas de una vez".into());
            }
            let mut v = vec![];
            for f in (r.f0..=r.f1).filter(|f| !h.filtrada(*f)) {
                for c in r.c0..=r.c1 {
                    v.push((f, c, None, Some(nuevo(self, l, h.estilo(f, c), f, c)?)));
                }
            }
            self.cambiar(l, i, v, r)?;
            self.altos(l, i, (r.f0..=r.f1.min(r.f0 + 5000)).collect());
            return Ok(());
        }
        self.entero(l, (i, r), |s, l| {
            let mut v = vec![];
            for (f, c) in h.en_rango(r) {
                v.push((f, c.col as u32, None, Some(nuevo(s, l, c.estilo, f, c.col as u32)?)));
            }
            if filas {
                // Where a row with its own style crosses the column, a cell is needed.
                for f in h.filas.iter().filter(|f| f.estilo.is_some()) {
                    for c in (r.c0..=r.c1).take(1000).filter(|c| h.celda(f.num, *c).is_none()) {
                        v.push((f.num, c, None, Some(nuevo(s, l, h.estilo(f.num, c), f.num, c)?)));
                    }
                }
                let mut tramos: Vec<(u32, u32, u16)> = vec![];
                let mut c = r.c0;
                while c <= r.c1 {
                    let t = h.estilos_col.iter().find(|e| c >= e.0 && c <= e.1);
                    let fin = t.map_or_else(|| h.estilos_col.iter().map(|e| e.0).filter(|x| *x > c).min().map_or(r.c1, |x| x - 1), |e| e.1).min(r.c1);
                    tramos.push((c, fin, nuevo(s, l, t.map_or(0, |e| e.2), 0, c)?));
                    c = fin + 1;
                }
                let hm = Arc::make_mut(&mut l.hojas[i]);
                let mut resto = vec![];
                for e in &hm.estilos_col {
                    if e.0 < r.c0 {
                        resto.push((e.0, e.1.min(r.c0 - 1), e.2));
                    }
                    if e.1 > r.c1 {
                        resto.push((e.0.max(r.c1 + 1), e.1, e.2));
                    }
                }
                for t in tramos {
                    s.k[i].cols.push((t.0, t.1, None, Some(t.2)));
                    resto.push(t);
                }
                resto.sort();
                hm.estilos_col = resto;
            } else {
                if r.f1 - r.f0 > 20_000 {
                    return Err("Son demasiadas filas de una vez".into());
                }
                for (a, b, _) in &h.estilos_col {
                    for c in (*a..=*b).take(1000) {
                        for f in (r.f0..=r.f1).filter(|f| h.celda(*f, c).is_none()) {
                            v.push((f, c, None, Some(nuevo(s, l, h.estilo(f, c), f, c)?)));
                        }
                    }
                }
                for f in (r.f0..=r.f1).filter(|f| !h.filtrada(*f)) {
                    let base = h.filas.binary_search_by_key(&f, |x| x.num).ok().and_then(|k| h.filas[k].estilo).unwrap_or(0);
                    let e = nuevo(s, l, base, f, MAX_COLS - 1)?;
                    let hm = Arc::make_mut(&mut l.hojas[i]);
                    match hm.filas.binary_search_by_key(&f, |x| x.num) {
                        Ok(k) => hm.filas[k].estilo = Some(e),
                        Err(k) => {
                            let ini = hm.filas.get(k).map_or(hm.celdas.len() as u32, |x| x.ini);
                            hm.filas.insert(k, Fila { num: f, ini, estilo: Some(e) });
                        }
                    }
                    s.k[i].filas.entry(f).or_default().1 = true;
                }
            }
            v.sort_by_key(|x| (x.0, x.1));
            v.dedup_by_key(|x| (x.0, x.1));
            s.cambiar_sin_apuntar(l, vec![(i, v)]).map(|_| ())
        })
    }
    /// Column width, in pixels. Zero hides them.
    pub fn ancho(&mut self, l: &mut Libro, i: usize, c0: u32, c1: u32, w: f32) -> R<()> {
        let r = Rango { f0: 0, c0, f1: MAX_FILAS - 1, c1 };
        let w = w.clamp(0., 1790.);
        if self.csv.is_some() {
            Arc::make_mut(&mut l.hojas[i]).ancho.poner(c0, c1, w);
            return Ok(());
        }
        crate::proteccion::permitido(&l.hojas[i], crate::proteccion::Permiso::FormatoColumnas)?;
        self.entero(l, (i, r), |s, l| {
            Arc::make_mut(&mut l.hojas[i]).ancho.poner(c0, c1, w);
            s.k[i].cols.push((c0, c1, Some(w), None));
            Ok(())
        })
    }
    pub fn alto(&mut self, l: &mut Libro, i: usize, f0: u32, f1: u32, t: f32) -> R<()> {
        let r = Rango { f0, c0: 0, f1, c1: MAX_COLS - 1 };
        let t = t.clamp(0., 546.);
        if self.csv.is_some() {
            Arc::make_mut(&mut l.hojas[i]).alto.poner(f0, f1, t);
            return Ok(());
        }
        if f1 - f0 > 100_000 {
            return Err("Son demasiadas filas de una vez".into());
        }
        crate::proteccion::permitido(&l.hojas[i], crate::proteccion::Permiso::FormatoFilas)?;
        self.entero(l, (i, r), |s, l| {
            let h = Arc::make_mut(&mut l.hojas[i]);
            h.alto.poner(f0, f1, t);
            for f in f0..=f1 {
                s.k[i].filas.entry(f).or_default().0 = Some((t, true));
                if let Err(k) = h.altos_fijos.binary_search(&f) {
                    h.altos_fijos.insert(k, f);
                }
            }
            Ok(())
        })
    }
    /// If the text no longer fits, the row grows, unless the user gave it a height.
    pub(crate) fn altos(&mut self, l: &mut Libro, i: usize, mut filas: Vec<u32>) {
        filas.sort_unstable();
        filas.dedup();
        for f in filas {
            let h = &l.hojas[i];
            let actual = h.alto.tam(f) as f32;
            if actual == 0. || h.altos_fijos.binary_search(&f).is_ok() {
                continue;
            }
            let mut t = 0f32;
            for c in h.fila(f).iter().filter(|c| c.tipo != Tipo::Vacia) {
                let col = c.col as u32;
                match h.combinada(f, col) {
                    Some(r) if r.f1 > r.f0 => {}
                    Some(r) => t = t.max(crate::lector::alto_auto(&l.estilos, &l.textos, h, c, h.ancho.pos(r.c1 + 1) - h.ancho.pos(r.c0))),
                    None => t = t.max(crate::lector::alto_auto(&l.estilos, &l.textos, h, c, h.ancho.tam(col))),
                }
            }
            if t > actual + 1. {
                Arc::make_mut(&mut l.hojas[i]).alto.poner(f, f, t);
                self.k[i].filas.entry(f).or_default().0 = Some((t, false));
            }
        }
    }
    /// Merges the cells of the range, or unmerges them if they already are.
    pub fn combinar(&mut self, l: &mut Libro, i: usize, r: Rango) -> R<()> {
        self.tabla_estilos()?;
        let h = &l.hojas[i];
        let dentro = |m: &Rango| m.f0 >= r.f0 && m.f1 <= r.f1 && m.c0 >= r.c0 && m.c1 <= r.c1;
        let hay = h.combinadas.iter().any(&dentro);
        if !hay && (r.f0, r.c0) == (r.f1, r.c1) {
            return Err("Selecciona varias celdas para combinarlas".into());
        }
        if h.tablas.iter().any(|t| t.rango.f0 <= r.f1 && t.rango.f1 >= r.f0 && t.rango.c0 <= r.c1 && t.rango.c1 >= r.c0) {
            return Err("Las celdas de una tabla no se pueden combinar".into());
        }
        if !hay {
            let llenas = h.en_rango(r).filter(|(_, c)| c.tipo != Tipo::Vacia).count();
            let primera = h.celda(r.f0, r.c0).is_some_and(|c| c.tipo != Tipo::Vacia);
            if llenas > primera as usize {
                return Err("Al combinar solo quedaría el primer dato: vacía antes las demás celdas".into());
            }
        }
        self.entero(l, (i, r), |s, l| {
            let h = Arc::make_mut(&mut l.hojas[i]);
            h.combinadas.retain(|m| !dentro(m));
            if !hay {
                if h.combinadas.iter().any(|m| m.f0 <= r.f1 && m.f1 >= r.f0 && m.c0 <= r.c1 && m.c1 >= r.c0) {
                    return Err("La selección corta otras celdas combinadas".into());
                }
                h.combinadas.push(r);
            }
            s.k[i].combinadas = true;
            Ok(())
        })?;
        if !hay {
            self.estilo(l, i, Rango::una(r.f0, r.c0), &|_, _| vec![Estilizar::AlinH(crate::estilos::AlinH::Centro)])?;
        }
        Ok(())
    }
    /// Changes the header or footer that comes out on paper.
    pub fn poner_zona(&mut self, l: &mut Libro, i: usize, pie: bool, texto: &str, numero: bool) -> R<()> {
        let t = texto.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&&");
        let z = match (t.is_empty(), numero) {
            (false, true) => format!("&L{t}&R&P"),
            (false, false) => format!("&C{t}"),
            (true, true) => "&C&P".into(),
            (true, false) => String::new(),
        };
        if z.encode_utf16().count() > 255 {
            return Err("Excel no admite más de 255 caracteres ahí".into());
        }
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.hojas[i]).impresion;
            *(if pie { &mut p.pie } else { &mut p.cabecera }) = z;
            s.k[i].impresion = true;
            Ok(())
        })
    }
    /// Changes how the sheet comes out on paper.
    pub fn pagina(&mut self, l: &mut Libro, i: usize, que: ooxml::papel::Pagina) -> R<()> {
        use ooxml::papel::{Pagina, MARGENES, PAPELES};
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.hojas[i]).impresion;
            let girada = |p: &crate::Impresion| p.papel.0 > p.papel.1;
            match que {
                Pagina::Girada(g) if g != girada(p) => p.papel = (p.papel.1, p.papel.0),
                Pagina::Girada(_) => {}
                Pagina::Papel(n) => {
                    let k = PAPELES[n as usize % PAPELES.len()];
                    let (a, b) = (k.1 as f32 / 20., k.2 as f32 / 20.);
                    p.papel = if girada(p) { (b, a) } else { (a, b) };
                }
                Pagina::Margenes(n) => {
                    let k = MARGENES[n as usize % MARGENES.len()];
                    let (v, h) = (k.1 as f32 / 20., k.2 as f32 / 20.);
                    p.margen[..4].copy_from_slice(&[h, h, v, v]);
                }
                Pagina::Ajustar(a) => {
                    p.ajustar = a;
                    p.escala = 1.;
                }
                Pagina::Cuadricula(c) => p.cuadricula = c,
            }
            s.k[i].impresion = true;
            Ok(())
        })
    }
    /// Freezes what is above and to the left of that cell, or unfreezes it.
    pub fn inmovilizar(&mut self, l: &mut Libro, i: usize, f: u32, c: u32) -> R<()> {
        self.tabla_estilos()?;
        if f > 1000 || c > 100 {
            return Err("Es demasiado para inmovilizarlo".into());
        }
        self.entero(l, (i, Rango::una(f, c)), |s, l| {
            let h = Arc::make_mut(&mut l.hojas[i]);
            h.fijas = if h.fijas != (0, 0) { (0, 0) } else { (f, c) };
            h.division = (0., 0.);
            s.k[i].fijas = true;
            Ok(())
        })
    }

    // ---------- Save ----------

    /// Moves into the package what has been recorded so far.
    pub(crate) fn volcar(&mut self, l: &Libro) -> R<()> {
        self.paquete.renovar();
        for i in 0..self.partes.len() {
            if self.k[i].vacio() {
                continue;
            }
            let b = self.paquete.parte(&self.partes[i]).map_err(err)?;
            let s = crate::trozos::texto(&b).map_err(err)?;
            drop(b);
            let n = volcar::hoja(&s, l, &l.hojas[i], &self.k[i]).map_err(err)?;
            self.paquete.poner(&self.partes[i].clone(), n.into_bytes());
            self.k[i] = Cambios::default();
        }
        if self.calcular {
            crate::estructura::pedir_calculo(&mut self.paquete, &self.parte_libro).map_err(err)?;
        }
        Ok(())
    }
    /// The file with all the changes, already checked.
    pub fn bytes(&mut self, l: &Libro) -> R<Vec<u8>> {
        if let Some(c) = &self.csv {
            return Ok(c.escribir(l, &self.k[0]));
        }
        self.volcar(l)?;
        let b = Arc::new(self.paquete.escribir().map_err(err)?);
        // It is read again in full before touching the user's file.
        let mut q = Paquete::de_compartido(b.clone()).map_err(err)?;
        let r = Libro::de_paquete(&mut q, &mut |_| {}).map_err(err)?;
        if let Some(d) = distinto(l, &r) {
            return Err(format!("La comprobación ha fallado en {d} y no se ha guardado nada"));
        }
        drop(q);
        Ok(Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
    }
    /// Turns what was a CSV into Excel.
    pub fn a_excel(&mut self, l: &mut Libro) -> R<()> {
        if self.csv.is_none() {
            return Ok(());
        }
        let mut q = crate::nuevo::plantilla(&l.hojas[0].nombre);
        let mut n = Libro::de_paquete(&mut q, &mut |_| {}).map_err(err)?;
        let mut e = Editor::de_paquete(q).map_err(err)?;
        let h = &l.hojas[0];
        let v: Vec<(u32, u32, Option<Contenido>, Option<u16>)> = (0..h.filas.len())
            .flat_map(|k| h.rango_fila(k).iter().map(move |c| (h.filas[k].num, c)))
            .map(|(f, c)| {
                let t = l.crudo(h, c);
                // Only clear numbers: «00123» or a phone number stay as text.
                let decimal = ooxml::regional::actual().decimal;
                let claro = !(t.len() > 1 && t.starts_with('0') && t[1..].chars().next() != Some(decimal)) && t.len() < 16;
                let x = entrada::numero(t, 0., false).filter(|x| claro && matches!(x.1, entrada::Clase::Numero)).map_or_else(|| Valor::Txt(t.into()), |x| Valor::Num(x.0));
                (f, c.col as u32, Some(Contenido::de(x)), None)
            })
            .collect();
        e.cambiar_sin_apuntar(&mut n, vec![(0, v)])?;
        Arc::make_mut(&mut n.hojas[0]).ancho = h.ancho.clone();
        for (a, b, w) in h.ancho.lista() {
            e.k[0].cols.push((a, b - 1, Some(w), None));
        }
        e.sig = self.sig + 1;
        e.id = self.sig;
        *self = e;
        *l = n;
        Ok(())
    }
}

fn caja(v: impl Iterator<Item = (u32, u32)>) -> Option<Rango> {
    v.fold(None, |r: Option<Rango>, (f, c)| {
        Some(r.map_or(Rango::una(f, c), |r| Rango { f0: r.f0.min(f), c0: r.c0.min(c), f1: r.f1.max(f), c1: r.c1.max(c) }))
    })
}

/// First difference between what is visible and what has been saved.
fn distinto(a: &Libro, b: &Libro) -> Option<String> {
    if a.hojas.len() != b.hojas.len() {
        return Some("el número de hojas".into());
    }
    for (x, y) in a.hojas.iter().zip(&b.hojas) {
        let todo = Rango { f0: 0, c0: 0, f1: MAX_FILAS, c1: MAX_COLS };
        let util = |c: &&Celda| c.tipo != Tipo::Vacia || c.estilo != 0 || c.formula;
        let mut p = x.en_rango(todo).filter(|c| util(&c.1));
        let mut q = y.en_rango(todo).filter(|c| util(&c.1));
        loop {
            let (m, n) = (p.next(), q.next());
            let igual = match (&m, &n) {
                (None, None) => break,
                (Some((f, c)), Some((g, d))) => {
                    let pos = (*f, c.col) == (*g, d.col) && c.estilo == d.estilo && c.formula == d.formula;
                    // Those with an unknown result are tried again when reading.
                    let sv = |h: &Hoja| h.sin_valor.contains(&(*f, c.col as u32));
                    let valor = sv(x) || sv(y) || c.tipo == Tipo::Error && d.tipo == Tipo::Error || match (c.tipo, d.tipo) {
                        (Tipo::Num, Tipo::Num) => c.dato == d.dato,
                        (Tipo::Propio | Tipo::Compartido, Tipo::Propio | Tipo::Compartido) => a.crudo(x, c) == b.crudo(y, d),
                        (s, t) => s == t && c.dato == d.dato,
                    };
                    pos && valor
                }
                _ => false,
            };
            if !igual {
                let (f, c) = m.or(n).map_or((0, 0), |x| (x.0, x.1.col as u32));
                return Some(format!("la celda {}{} de «{}»", crate::letras(c), f + 1, x.nombre));
            }
        }
        if x.nombre != y.nombre || x.combinadas.len() != y.combinadas.len() {
            return Some(format!("la hoja «{}»", x.nombre));
        }
    }
    None
}

impl Hoja {
    /// Whatever was computed from the data is no longer valid.
    fn olvidar(&mut self) {
        for r in &mut self.condicional {
            r.olvidar();
        }
    }
    /// Sets, changes or removes many cells at once.
    #[allow(clippy::type_complexity)]
    pub(crate) fn poner_muchas(&mut self, mut v: Vec<(u32, u32, Option<Celda>, Option<Formula>)>) {
        for x in &v {
            if x.2.is_some_and(|c| c.tipo != Tipo::Vacia) {
                self.usadas = (self.usadas.0.max(x.0 + 1), self.usadas.1.max(x.1 + 1));
            }
        }
        v.sort_by_key(|x| (x.0, x.1));
        let hay = |h: &Hoja, f: u32, c: u32| h.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1));
        // Without new or removed formulas there is no need to touch their list.
        if v.iter().any(|x| x.3.is_some() || hay(self, x.0, x.1).is_ok()) {
            if v.len() < 16 {
                for x in &mut v {
                    match (hay(self, x.0, x.1), x.3.take()) {
                        (Ok(k), Some(n)) => self.formulas[k].2 = n,
                        (Ok(k), None) => {
                            self.formulas.remove(k);
                        }
                        (Err(k), Some(n)) => self.formulas.insert(k, (x.0, x.1 as u16, n)),
                        _ => {}
                    }
                }
            } else {
                let quitar: std::collections::HashSet<(u32, u16)> = v.iter().map(|x| (x.0, x.1 as u16)).collect();
                self.formulas.retain(|x| !quitar.contains(&(x.0, x.1)));
                self.formulas.extend(v.iter_mut().filter_map(|x| x.3.take().map(|n| (x.0, x.1 as u16, n))));
                self.formulas.sort_by_key(|x| (x.0, x.1));
            }
        }
        if v.iter().all(|x| x.2.is_some() && self.celda(x.0, x.1).is_some()) {
            for (f, c, n, _) in v {
                if let (Some(k), Some(n)) = (self.celda_mut(f, c), n) {
                    *k = n;
                }
            }
            return;
        }
        let (filas, celdas) = (std::mem::take(&mut self.filas), std::mem::take(&mut self.celdas));
        self.celdas.reserve(celdas.len() + v.len());
        let mut v = v.into_iter().peekable();
        let mut i = 0;
        loop {
            let a = filas.get(i).map(|f| f.num);
            let f = match (a, v.peek().map(|x| x.0)) {
                (None, None) => break,
                (Some(a), Some(b)) => a.min(b),
                (a, b) => a.or(b).unwrap_or(0),
            };
            let ini = self.celdas.len() as u32;
            let (mut viejas, mut estilo): (&[Celda], _) = (&[], None);
            if a == Some(f) {
                let fin = filas.get(i + 1).map_or(celdas.len(), |x| x.ini as usize);
                viejas = &celdas[filas[i].ini as usize..fin];
                estilo = filas[i].estilo;
                i += 1;
            }
            let mut k = 0;
            while let Some((_, c, n, _)) = v.next_if(|x| x.0 == f) {
                let j = k + viejas[k..].partition_point(|x| (x.col as u32) < c);
                self.celdas.extend_from_slice(&viejas[k..j]);
                k = j + viejas.get(j).is_some_and(|x| x.col as u32 == c) as usize;
                self.celdas.extend(n);
            }
            self.celdas.extend_from_slice(&viejas[k..]);
            if self.celdas.len() as u32 > ini || estilo.is_some() {
                self.filas.push(Fila { num: f, ini, estilo });
            }
        }
    }
}
