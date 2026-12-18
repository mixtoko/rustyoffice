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
    let l = t.to_lowercase();
    if l.contains("://") || l.starts_with("www.") || l.starts_with("mailto:") || t.contains('\\') {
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
        let cs: Vec<(usize, char)> = t.char_indices().collect();
        let fin = |j: usize| cs.get(j).map_or(t.len(), |x| x.0);
        let mut k = 0;
        while k < cs.len() {
            if !letra(cs[k].1) {
                k += 1;
                continue;
            }
            let a = k;
            let mut j = k + 1;
            loop {
                while j < cs.len() && (letra(cs[j].1) || invisible(cs[j].1)) {
                    j += 1;
                }
                if j + 1 < cs.len() && union(cs[j].1) && letra(cs[j + 1].1) {
                    j += 2;
                    continue;
                }
                break;
            }
            let w = &t[cs[a].0..fin(j)];
            if revisable(w) {
                v.push((base + cs[a].0, base + fin(j)));
            }
            k = j;
        }
    }
    v
}
