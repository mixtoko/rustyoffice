//! Herramientas de datos: rellenar series, ordenar por varias columnas, quitar duplicados
//! y repartir un texto en columnas.
use crate::edicion::{Contenido, Editor, R, MAX_CELDAS};
use crate::evaluar::{comparar, valor_celda, Valor};
use crate::{funciones, Libro, Rango};
use ooxml::formato::{fecha, serie};
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unidad {
    Dia,
    Laborable,
    Mes,
    Anio,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Serie {
    Lineal,
    Geometrica,
    Fecha(Unidad),
}

/// El paso `n` de una serie de fechas.
fn fecha_mas(d: f64, u: Unidad, n: f64, f1904: bool) -> Option<f64> {
    let n = n.round() as i64;
    match u {
        Unidad::Dia => Some(d + n as f64),
        Unidad::Laborable => {
            // Se salta sábados y domingos.
            let (mut x, mut k) = (d.floor() as i64, n.abs());
            let paso = n.signum();
            while k > 0 {
                x += paso;
                if !matches!(fecha(x, f1904).3, 0 | 6) {
                    k -= 1;
                }
            }
            Some(x as f64 + d.fract())
        }
        Unidad::Mes | Unidad::Anio => {
            let (a, m, dia, _) = fecha(d.floor() as i64, f1904);
            let meses = a * 12 + m as i64 - 1 + if u == Unidad::Mes { n } else { n * 12 };
            let (a, m) = (meses.div_euclid(12), meses.rem_euclid(12) as u32 + 1);
            // El 31 de un mes corto se queda en su último día.
            (0..4).find_map(|k| serie(a, m, dia.saturating_sub(k).max(1), f1904)).map(|s| s + d.fract())
        }
    }
}
/// Valor que ordena: vacías al final, errores antes que ellas.
fn orden(a: &Valor, b: &Valor) -> Ordering {
    use Ordering::*;
    match (a, b) {
        (Valor::Vacio, Valor::Vacio) => Equal,
        (Valor::Vacio, _) => Greater,
        (_, Valor::Vacio) => Less,
        (Valor::Error(_), Valor::Error(_)) => Equal,
        (Valor::Error(_), _) => Greater,
        (_, Valor::Error(_)) => Less,
        (x, y) => comparar(x, y).unwrap_or(Equal),
    }
}
/// Clave para comparar sin distinguir mayúsculas.
fn clave(v: &Valor) -> String {
    match v {
        Valor::Num(n) => format!("n{n}"),
        Valor::Txt(t) => format!("t{}", t.to_lowercase()),
        Valor::Log(b) => format!("l{b}"),
        Valor::Vacio => "v".into(),
        Valor::Error(e) => format!("e{e}"),
    }
}

impl Editor {
    /// Rellena el rango con una serie que empieza en su primera fila (o columna).
    pub fn rellenar_serie(&mut self, l: &mut Libro, i: usize, r: Rango, en_filas: bool, tipo: Serie, paso: f64, limite: Option<f64>) -> R<Rango> {
        if !paso.is_finite() || paso == 0. && tipo != Serie::Lineal {
            return Err("El incremento no vale".into());
        }
        let h = &l.hojas[i];
        // Sin límite, una columna entera no se llena hasta abajo.
        let largo = if en_filas { r.c1 - r.c0 + 1 } else { r.f1 - r.f0 + 1 };
        let lineas = if en_filas { r.f1 - r.f0 + 1 } else { r.c1 - r.c0 + 1 };
        if lineas as u64 * largo as u64 > MAX_CELDAS && limite.is_none() {
            return Err("Son demasiadas celdas: elige hasta dónde o pon un límite".into());
        }
        let f1904 = l.f1904;
        let mut v = vec![];
        let mut hasta = r;
        for k in 0..lineas {
            let (f0, c0) = if en_filas { (r.f0 + k, r.c0) } else { (r.f0, r.c0 + k) };
            let Valor::Num(x0) = valor_celda(l, h, f0, c0) else { continue };
            let estilo = h.estilo(f0, c0);
            let mut x = x0;
            for n in 1..largo {
                x = match tipo {
                    Serie::Lineal => x + paso,
                    Serie::Geometrica => x * paso,
                    Serie::Fecha(u) => match fecha_mas(x0, u, paso * n as f64, f1904) {
                        Some(d) => d,
                        None => break,
                    },
                };
                if !x.is_finite() || limite.is_some_and(|m| if paso >= 0. || tipo == Serie::Geometrica { x > m } else { x < m }) {
                    break;
                }
                let (f, c) = if en_filas { (f0, c0 + n) } else { (f0 + n, c0) };
                v.push((f, c, Some(Contenido::de(Valor::Num(x))), Some(estilo)));
                if v.len() as u64 > MAX_CELDAS {
                    return Err("Son demasiadas celdas de una vez".into());
                }
            }
        }
        if v.is_empty() {
            return Err("La primera celda tiene que ser un número o una fecha".into());
        }
        if limite.is_some() {
            let (fm, cm) = v.iter().fold((r.f0, r.c0), |a, x| (a.0.max(x.0), a.1.max(x.1)));
            hasta = Rango { f1: fm, c1: cm, ..r };
        }
        self.cambiar(l, i, v, hasta)?;
        Ok(hasta)
    }

    /// Ordena las filas del rango por varias columnas, la primera la que más manda.
    pub fn ordenar_por(&mut self, l: &mut Libro, i: usize, r: Rango, claves: &[(u32, bool)], encabezado: bool) -> R<()> {
        let h = &l.hojas[i];
        if claves.is_empty() {
            return Ok(());
        }
        if h.combinadas.iter().any(|m| m.f0 <= r.f1 && m.f1 >= r.f0 && m.c0 <= r.c1 && m.c1 >= r.c0) {
            return Err("No se puede ordenar con celdas combinadas".into());
        }
        let r = Rango { f1: r.f1.min(h.usadas.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.usadas.1.max(1) - 1).max(r.c0), ..r };
        let f0 = r.f0 + encabezado as u32;
        if f0 > r.f1 {
            return Ok(());
        }
        let sitios: Vec<u32> = (f0..=r.f1).filter(|f| !h.filtrada(*f)).collect();
        let mut filas: Vec<(u32, Vec<Valor>)> = sitios.iter().map(|&f| (f, claves.iter().map(|k| valor_celda(l, h, f, k.0)).collect())).collect();
        filas.sort_by(|a, b| {
            for (k, (_, desc)) in claves.iter().enumerate() {
                let o = orden(&a.1[k], &b.1[k]);
                // Las vacías van al final también de mayor a menor.
                let vacia = matches!(a.1[k], Valor::Vacio) || matches!(b.1[k], Valor::Vacio);
                let o = if *desc && !vacia { o.reverse() } else { o };
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        });
        let orden: Vec<u32> = filas.into_iter().map(|x| x.0).collect();
        self.reponer(l, i, r, &sitios, &orden)
    }
    /// Pone en cada fila de `sitios` la fila `de` correspondiente, dentro de las columnas de `r`.
    fn reponer(&mut self, l: &mut Libro, i: usize, r: Rango, sitios: &[u32], de: &[u32]) -> R<()> {
        let h = &l.hojas[i];
        let mut v = vec![];
        for (k, &f) in sitios.iter().enumerate() {
            let d = de.get(k).copied();
            if d == Some(f) {
                continue;
            }
            for c in r.c0..=r.c1 {
                match d {
                    Some(d) => {
                        if h.celda(d, c).is_none() && h.celda(f, c).is_none() {
                            continue;
                        }
                        let mut x = Self::contenido(l, i, d, c);
                        x.formula = x.formula.map(|t| funciones::desplazar(&t, f as i64 - d as i64, 0));
                        v.push((f, c, Some(x), Some(h.estilo(d, c))));
                    }
                    // Lo que sobra al final, vacío y con el formato de su columna.
                    None if h.celda(f, c).is_some() => v.push((f, c, Some(Contenido::vacio()), None)),
                    None => {}
                }
            }
        }
        if v.len() as u64 > MAX_CELDAS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        self.cambiar(l, i, v, r)
    }

    /// Quita las filas repetidas en esas columnas; se queda la primera. Devuelve cuántas.
    pub fn quitar_duplicados(&mut self, l: &mut Libro, i: usize, r: Rango, cols: &[u32], encabezado: bool) -> R<usize> {
        let h = &l.hojas[i];
        if cols.is_empty() {
            return Err("Elige al menos una columna".into());
        }
        if h.hay_filtradas(r.f0, r.f1) {
            return Err("Quita antes el filtro".into());
        }
        let r = Rango { f1: r.f1.min(h.usadas.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.usadas.1.max(1) - 1).max(r.c0), ..r };
        let f0 = r.f0 + encabezado as u32;
        if f0 > r.f1 {
            return Ok(0);
        }
        let mut vistas = HashSet::new();
        let sitios: Vec<u32> = (f0..=r.f1).collect();
        let quedan: Vec<u32> = sitios.iter().copied().filter(|&f| vistas.insert(cols.iter().map(|&c| clave(&valor_celda(l, h, f, c))).collect::<Vec<_>>())).collect();
        let n = sitios.len() - quedan.len();
        if n > 0 {
            self.reponer(l, i, r, &sitios, &quedan)?;
        }
        Ok(n)
    }

    /// Reparte el texto de una columna en las de su derecha. `separadores` vacío: por espacios.
    pub fn texto_en_columnas(&mut self, l: &mut Libro, i: usize, r: Rango, separadores: &[char], juntar: bool) -> R<Rango> {
        if r.c0 != r.c1 {
            return Err("Elige una sola columna".into());
        }
        let h = &l.hojas[i];
        let r = Rango { f1: r.f1.min(h.usadas.0.max(1) - 1).max(r.f0), ..r };
        let mut v = vec![];
        let mut ancho = 0;
        for f in r.f0..=r.f1 {
            if h.celda(f, r.c0).is_none_or(|x| x.formula) {
                continue;
            }
            let t = l.visible(h, f, r.c0);
            let trozos: Vec<&str> = t.split(|c: char| if separadores.is_empty() { c == ' ' } else { separadores.contains(&c) }).collect();
            let trozos: Vec<&str> = if juntar { trozos.into_iter().filter(|s| !s.is_empty()).collect() } else { trozos };
            if trozos.len() < 2 {
                continue;
            }
            ancho = ancho.max(trozos.len() as u32);
            for (k, s) in trozos.into_iter().enumerate() {
                v.push((f, r.c0 + k as u32, s.trim().to_string()));
            }
            if v.len() as u64 > MAX_CELDAS {
                return Err("Son demasiadas celdas de una vez".into());
            }
        }
        if v.is_empty() {
            return Err("No hay nada que separar con eso".into());
        }
        if r.c0 as u64 + ancho as u64 > crate::MAX_COLS as u64 {
            return Err("No cabe en la hoja".into());
        }
        // Se escribe como si se tecleara: los números y las fechas lo son.
        self.escribir(l, i, v)?;
        Ok(Rango { c1: r.c0 + ancho - 1, ..r })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;

    fn libro(v: &[(&str, &str)]) -> (Libro, Editor) {
        let mut q = crate::nuevo::plantilla("H");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        let v = v.iter().map(|(a, t)| {
            let (f, c) = crate::referencia(a).unwrap();
            (f, c, t.to_string())
        });
        e.escribir(&mut l, 0, v.collect()).unwrap();
        (l, e)
    }
    fn col(l: &Libro, a1: &str) -> Vec<String> {
        let r = Rango::leer(a1).unwrap();
        (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.hojas[0], f, c)).collect()
    }

    #[test]
    fn series_lineales_y_de_fechas() {
        let (mut l, mut e) = libro(&[("A1", "1"), ("B1", "31/01/2024"), ("C1", "29/02/2024"), ("D1", "05/01/2024")]);
        e.rellenar_serie(&mut l, 0, Rango::leer("A1:A5").unwrap(), false, Serie::Lineal, 2.5, None).unwrap();
        assert_eq!(col(&l, "A1:A5"), ["1", "3,5", "6", "8,5", "11"]);
        e.rellenar_serie(&mut l, 0, Rango::leer("B1:B4").unwrap(), false, Serie::Fecha(Unidad::Mes), 1., None).unwrap();
        assert_eq!(col(&l, "B1:B4"), ["31/01/2024", "29/02/2024", "31/03/2024", "30/04/2024"]);
        e.rellenar_serie(&mut l, 0, Rango::leer("C1:C3").unwrap(), false, Serie::Fecha(Unidad::Anio), 1., None).unwrap();
        assert_eq!(col(&l, "C1:C3"), ["29/02/2024", "28/02/2025", "28/02/2026"]);
        // Viernes: el siguiente laborable es el lunes.
        e.rellenar_serie(&mut l, 0, Rango::leer("D1:D3").unwrap(), false, Serie::Fecha(Unidad::Laborable), 1., None).unwrap();
        assert_eq!(col(&l, "D1:D3"), ["05/01/2024", "08/01/2024", "09/01/2024"]);
        // Con límite, en una columna entera, y en filas.
        let hasta = e.rellenar_serie(&mut l, 0, Rango { f0: 0, c0: 4, f1: crate::MAX_FILAS - 1, c1: 4 }, false, Serie::Lineal, 10., Some(35.)).unwrap_err();
        assert!(hasta.contains("primera celda"));
        e.escribir(&mut l, 0, vec![(0, 4, "5".into())]).unwrap();
        let hasta = e.rellenar_serie(&mut l, 0, Rango { f0: 0, c0: 4, f1: crate::MAX_FILAS - 1, c1: 4 }, false, Serie::Lineal, 10., Some(35.)).unwrap();
        assert_eq!(hasta, Rango::leer("E1:E4").unwrap());
        e.rellenar_serie(&mut l, 0, Rango::leer("A1:C1").unwrap(), true, Serie::Geometrica, 3., None).unwrap();
        assert_eq!(col(&l, "A1:C1"), ["1", "3", "9"]);
    }

    #[test]
    fn ordenar_por_varias_columnas() {
        let (mut l, mut e) = libro(&[("A1", "Nombre"), ("B1", "Edad"), ("A2", "Luis"), ("B2", "30"), ("A3", "Ana"), ("B3", "40"), ("A4", "Luis"), ("B4", "20"), ("A5", "ana"), ("B5", "10")]);
        e.ordenar_por(&mut l, 0, Rango::leer("A1:B5").unwrap(), &[(0, false), (1, true)], true).unwrap();
        assert_eq!(col(&l, "A1:B5"), ["Nombre", "Edad", "Ana", "40", "ana", "10", "Luis", "30", "Luis", "20"]);
    }

    #[test]
    fn duplicados_y_texto_en_columnas() {
        let (mut l, mut e) = libro(&[("A1", "x"), ("A2", "Ana"), ("B2", "1"), ("A3", "ana"), ("B3", "1"), ("A4", "Eva"), ("B4", "2"), ("A5", "Ana"), ("B5", "3")]);
        assert_eq!(e.quitar_duplicados(&mut l, 0, Rango::leer("A1:B5").unwrap(), &[0], true).unwrap(), 2);
        assert_eq!(col(&l, "A1:B5"), ["x", "", "Ana", "1", "Eva", "2", "", "", "", ""]);
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(e.quitar_duplicados(&mut l, 0, Rango::leer("A1:B5").unwrap(), &[0, 1], true).unwrap(), 1);
        assert_eq!(col(&l, "A2:B5"), ["Ana", "1", "Eva", "2", "Ana", "3", "", ""]);
        let (mut l, mut e) = libro(&[("A1", "García;Ana;30"), ("A2", "Pérez;;7")]);
        let r = e.texto_en_columnas(&mut l, 0, Rango::leer("A1:A2").unwrap(), &[';'], false).unwrap();
        assert_eq!(r, Rango::leer("A1:C2").unwrap());
        assert_eq!(col(&l, "A1:C2"), ["García", "Ana", "30", "Pérez", "", "7"]);
        assert_eq!(l.hojas[0].celda(0, 2).map(|c| c.tipo), Some(crate::Tipo::Num));
    }
}
