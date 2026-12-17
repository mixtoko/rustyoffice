//! Texto que se está escribiendo: cursor, selección y teclas de siempre.
use crate::interfaz::{Mods, Tecla};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Campo {
    pub texto: String,
    pub cur: usize,
    pub ancla: usize,
}
impl Campo {
    pub fn nuevo(s: &str) -> Campo {
        Campo { texto: s.into(), cur: s.len(), ancla: s.len() }
    }
    pub fn todo(&mut self) {
        (self.ancla, self.cur) = (0, self.texto.len());
    }
    pub fn rango(&self) -> (usize, usize) {
        (self.cur.min(self.ancla), self.cur.max(self.ancla))
    }
    pub fn elegido(&self) -> &str {
        let (a, b) = self.rango();
        &self.texto[a..b]
    }
    pub fn poner(&mut self, i: usize, ampliar: bool) {
        let mut i = i.min(self.texto.len());
        while !self.texto.is_char_boundary(i) {
            i -= 1;
        }
        self.cur = i;
        if !ampliar {
            self.ancla = i;
        }
    }
    pub fn insertar(&mut self, s: &str) {
        let (a, b) = self.rango();
        // Más de lo que cabe en una celda no sirve para nada.
        let s: String = s.chars().take(32_768).collect();
        self.texto.replace_range(a..b, &s);
        self.poner(a + s.len(), false);
    }
    fn vecino(&self, i: usize, d: i32, palabra: bool) -> usize {
        let t = &self.texto;
        let letra = |c: char| c.is_alphanumeric() || c == '_';
        if d < 0 {
            let mut v = t[..i].char_indices().rev().peekable();
            let Some((mut p, _)) = v.next() else { return 0 };
            if palabra {
                let mut dentro = t[p..].starts_with(letra);
                for (q, c) in v {
                    if dentro && !letra(c) {
                        break;
                    }
                    dentro |= letra(c);
                    p = q;
                }
            }
            p
        } else {
            let mut v = t[i..].char_indices().map(|(p, c)| (p + i, c));
            let Some((p, c)) = v.next() else { return t.len() };
            if !palabra {
                return p + c.len_utf8();
            }
            let mut fuera = !letra(c);
            for (q, c) in v {
                if fuera && letra(c) {
                    return q;
                }
                fuera |= !letra(c);
            }
            t.len()
        }
    }
    fn linea(&self, i: usize) -> (usize, usize) {
        let a = self.texto[..i].rfind('\n').map_or(0, |k| k + 1);
        (a, self.texto[i..].find('\n').map_or(self.texto.len(), |k| i + k))
    }
    /// Sube o baja una línea, si la hay.
    fn vertical(&mut self, d: i32, m: Mods) -> bool {
        let (a, b) = self.linea(self.cur);
        let col = self.texto[a..self.cur].chars().count();
        let (x, y) = if d < 0 {
            if a == 0 {
                return false;
            }
            self.linea(a - 1)
        } else {
            if b == self.texto.len() {
                return false;
            }
            self.linea(b + 1)
        };
        let i = self.texto[x..y].char_indices().nth(col).map_or(y, |c| x + c.0);
        self.poner(i, m.mayus);
        true
    }
    /// Devuelve si la tecla era para el campo.
    pub fn tecla(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> bool {
        let (a, b) = self.rango();
        match k {
            Tecla::Izq | Tecla::Der => {
                let d = if k == Tecla::Izq { -1 } else { 1 };
                if a != b && !m.mayus {
                    self.poner(if d < 0 { a } else { b }, false);
                } else {
                    self.poner(self.vecino(self.cur, d, m.ctrl), m.mayus);
                }
            }
            Tecla::Arr => return self.vertical(-1, m),
            Tecla::Aba => return self.vertical(1, m),
            Tecla::Inicio => self.poner(if m.ctrl { 0 } else { self.linea(self.cur).0 }, m.mayus),
            Tecla::Fin => self.poner(if m.ctrl { self.texto.len() } else { self.linea(self.cur).1 }, m.mayus),
            Tecla::Borrar | Tecla::Supr => {
                if a == b {
                    self.ancla = self.vecino(self.cur, if k == Tecla::Borrar { -1 } else { 1 }, m.ctrl);
                }
                self.insertar("");
            }
            Tecla::Letra('a') if m.ctrl => self.todo(),
            Tecla::Letra(_) if !m.ctrl && !m.alt => {
                let s: String = texto.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if !s.is_empty() {
                    self.insertar(&s);
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn escribe_y_mueve() {
        let mut c = Campo::nuevo("año nuevo");
        let n = Mods::default();
        let ctrl = Mods { ctrl: true, ..n };
        let may = Mods { mayus: true, ..n };
        c.tecla(Tecla::Izq, ctrl, None);
        c.tecla(Tecla::Letra('e'), n, Some("é"));
        assert_eq!(c.texto, "año énuevo");
        c.tecla(Tecla::Inicio, n, None);
        c.tecla(Tecla::Der, n, None);
        c.tecla(Tecla::Der, may, None);
        assert_eq!(c.elegido(), "ñ");
        c.tecla(Tecla::Letra('n'), n, Some("n"));
        c.tecla(Tecla::Supr, ctrl, None);
        assert_eq!(c.texto, "anénuevo");
        c.tecla(Tecla::Letra('a'), ctrl, None);
        c.tecla(Tecla::Borrar, n, None);
        c.tecla(Tecla::Borrar, n, None);
        assert_eq!(c.texto, "");
        c.insertar("uno\ndós\nx");
        assert!(c.tecla(Tecla::Arr, n, None) && c.tecla(Tecla::Fin, n, None));
        assert_eq!(&c.texto[c.cur..], "\nx");
        assert!(c.tecla(Tecla::Arr, n, None) && !c.tecla(Tecla::Arr, n, None));
        c.tecla(Tecla::Letra('a'), ctrl, None);
        c.tecla(Tecla::Der, ctrl, None);
        assert_eq!(c.cur, c.texto.len());
    }
}
