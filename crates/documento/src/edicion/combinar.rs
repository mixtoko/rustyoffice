//! Combinar correspondencia sobre el documento que se edita.
use super::*;
use crate::combinar::{campos_xml, instruccion, rotulo, CampoVisto, Origen, Plantilla};

impl Editor {
    /// Mete un campo de combinación en el cursor. Se ve como «Nombre» hasta que se combina.
    pub fn insertar_campo_combinar(&mut self, sel: Seleccion, nombre: &str) -> R<Seleccion> {
        let nombre: String = nombre.chars().filter(|c| !c.is_control()).take(100).collect();
        let nombre = nombre.trim().to_string();
        if nombre.is_empty() {
            return Err("el campo no tiene nombre".into());
        }
        let (texto, instr) = (rotulo(&nombre), instruccion(&nombre));
        self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let f = e.fuentes(a.p);
            let (pp, i, mut x) = e.donde(a.p)?;
            // Se escribe un tabulador en una tirada propia, con el formato del sitio, y se cambia por el campo.
            e.insertar_en(&mut x, &f, a.i, "\t");
            let viejos: HashSet<u32> = f.iter().map(|y| y.id).collect();
            let mut tab = None;
            x.recorrer(&mut |y| {
                if y.es("tab") && !viejos.contains(&y.id) && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let c = tab.and_then(|t| x.camino(t)).filter(|c| c.len() >= 2).ok_or("no se puede poner un campo aquí")?;
            let (dentro, k) = (&c[..c.len() - 2], c[c.len() - 2]);
            let mut r = match x.en(&c[..c.len() - 1]) {
                Some(r) if r.es("r") => r.clone(),
                _ => return Err("no se puede poner un campo aquí".into()),
            };
            let mut t = e.e("t", &[]);
            poner_t(&mut t, &texto);
            for h in r.hijos.iter_mut() {
                if matches!(h, Hijo::E(y) if y.es("tab")) {
                    *h = Hijo::E(t.clone());
                }
            }
            let mut campo = e.e("fldSimple", &[("instr", &instr)]);
            campo.hijos.push(Hijo::E(r));
            let padre = x.en_mut(dentro).ok_or("no se puede poner un campo aquí")?;
            padre.hijos[k] = Hijo::E(campo);
            e.poner_parrafo(pp, i, x);
            let s = Sitio { p: a.p, i: a.i + texto.len() as u32 };
            Ok((s, s))
        })
    }
    /// Campos de combinación de los párrafos que se editan, en orden.
    pub fn campos_combinar(&self) -> Vec<CampoVisto> {
        let mut por: HashMap<u32, &Parrafo> = HashMap::new();
        for s in &self.doc.secciones {
            parrafos(&s.bloques, &mut |p| {
                if p.id != 0 {
                    por.insert(p.id, p);
                }
            });
        }
        let mut v = vec![];
        self.arbol.raiz.recorrer(&mut |e| {
            let Some(p) = por.get(&e.id).filter(|_| e.es("p")) else { return };
            for c in campos_xml(e) {
                let mut r: Option<(u32, u32)> = None;
                for (a, f) in tramos(&p.fuentes).filter(|x| x.1.largo > 0 && c.textos.contains(&x.1.id)) {
                    let b = a + f.largo;
                    r = Some(r.map_or((a, b), |r| (r.0.min(a), r.1.max(b))));
                }
                if let Some((a, b)) = r {
                    v.push(CampoVisto { p: p.id, a, b, campo: c.campo });
                }
            }
        });
        v
    }
    /// El documento tal como está, preparado para generar una copia por registro.
    pub fn plantilla_combinar(&mut self) -> R<Plantilla> {
        self.q.renovar();
        self.q.poner(&self.parte, self.arbol.escribir());
        let b = self.q.escribir().map_err(err)?;
        Plantilla::nueva(b, &self.parte, &self.arbol)
    }
    /// Archivo de datos que tiene guardado el documento.
    pub fn origen_combinar(&mut self) -> Option<Origen> {
        self.q.renovar();
        let parte = self.parte.clone();
        crate::combinar::leer_origen(&mut self.q, &parte)
    }
    /// Guarda el archivo de datos en el documento, o lo quita. Queda por guardar, pero no se deshace.
    pub fn poner_origen_combinar(&mut self, o: Option<&Origen>) -> R<()> {
        if self.origen_combinar().as_ref() == o {
            return Ok(());
        }
        let parte = self.parte.clone();
        crate::combinar::poner_origen(&mut self.q, &parte, o).map_err(err)?;
        self.por_guardar();
        Ok(())
    }
    /// Lo que hay no está guardado en ningún sitio, como un documento generado.
    pub fn por_guardar(&mut self) {
        self.guardado = u64::MAX;
    }
}
