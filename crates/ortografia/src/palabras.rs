//! Corte de un texto en palabras que revisar, con las reglas de LibreOffice por defecto:
//! no se miran direcciones web, correos, números, palabras con cifras ni siglas.

/// Parte de una palabra (las cifras también, para luego descartarla entera).
fn letra(c: char) -> bool {
    c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c)
}
/// No cambia la palabra: guion blando y uniones invisibles.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200d}' | '\u{2060}')
}
/// Une dos trozos de una misma palabra si hay letras a los dos lados.
fn union(c: char) -> bool {
    matches!(c, '\'' | '’' | '-' | '\u{2011}')
}

fn es_direccion(t: &str) -> bool {
    let empieza = |p: &str| t.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p));
    if t.contains("://") || empieza("www.") || empieza("mailto:") || t.contains('\\') {
        return true;
    }
    if let Some(i) = t.find('@') {
        if t[i + 1..].contains('.') && i > 0 {
            return true;
        }
    }
    t.starts_with('/') && t.matches('/').count() >= 2
}

/// Se debe mirar: sin cifras, con dos letras o más, no todo en mayúsculas y no demasiado larga.
pub fn revisable(w: &str) -> bool {
    if w.len() > crate::MAX_PALABRA || w.chars().any(|c| c.is_numeric() || c >= '\u{2e80}') {
        return false;
    }
    let letras = w.chars().filter(|c| c.is_alphabetic()).count();
    letras >= 2 && !w.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase)
}

/// Palabras que revisar en un texto, como rangos de bytes.
pub fn palabras(s: &str) -> Vec<(usize, usize)> {
    let mut v = vec![];
    let mut ini = 0;
    for t in s.split(|c: char| c.is_whitespace() || c == '\u{200b}') {
        let base = ini;
        ini += t.len() + s[base + t.len()..].chars().next().map_or(0, char::len_utf8);
        if t.is_empty() || es_direccion(t) {
            continue;
        }
        // Sin copiar: se recorre con dos pasos de anticipación.
        let mut it = t.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if !letra(c) {
                continue;
            }
            let mut fin = i + c.len_utf8();
            loop {
                while let Some(&(j, d)) = it.peek().filter(|x| letra(x.1) || invisible(x.1)) {
                    fin = j + d.len_utf8();
                    it.next();
                }
                // Un apóstrofo o guion con letra detrás sigue la palabra.
                let mut otra = it.clone();
                match (otra.next(), otra.next()) {
                    (Some((_, u)), Some((j, d))) if union(u) && letra(d) => {
                        fin = j + d.len_utf8();
                        it = otra;
                    }
                    _ => break,
                }
            }
            if revisable(&t[i..fin]) {
                v.push((base + i, base + fin));
            }
        }
    }
    v
}
