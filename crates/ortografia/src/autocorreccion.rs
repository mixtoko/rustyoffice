//! AutoCorrect while typing, with LibreOffice's rules and defaults: pure functions on the
//! text before the cursor, so every app (Writer, Calc cells, Impress text) shares them.
//! They only look at the end of that text, never at the whole document.
use std::collections::{BTreeMap, BTreeSet};

/// Which rules are on. Everything but word completion, as in LibreOffice.
#[derive(Clone, Debug, PartialEq)]
pub struct Opciones {
    pub mayuscula_frase: bool,
    pub dos_mayusculas: bool,
    pub reemplazar: bool,
    pub comillas_dobles: bool,
    pub comillas_simples: bool,
    pub guiones: bool,
    /// `*bold*` and `_underline_` (only in text documents).
    pub negrita_subrayado: bool,
    /// Web and mail addresses become hyperlinks (only in text documents).
    pub enlaces: bool,
    /// Word completion (only in text documents): off by default, like a quiet editor.
    pub completar: bool,
}
impl Default for Opciones {
    fn default() -> Self {
        Opciones { mayuscula_frase: true, dos_mayusculas: true, reemplazar: true, comillas_dobles: true, comillas_simples: true, guiones: true, negrita_subrayado: true, enlaces: true, completar: false }
    }
}
/// Settings keys, in the order the options dialog lists them, with their labels.
pub const CLAVES: [(&str, &str); 9] = [
    ("mayuscula_frase", "Poner en mayúscula la primera letra de cada frase"),
    ("dos_mayusculas", "Corregir DOs MAyúsculas iniciales"),
    ("reemplazar", "Usar la tabla de reemplazo"),
    ("comillas_dobles", "Comillas dobles tipográficas"),
    ("comillas_simples", "Comillas simples y apóstrofo tipográficos"),
    ("guiones", "Reemplazar guiones (-- y « - » por –)"),
    ("negrita_subrayado", "*Negrita* y _subrayado_ automáticos"),
    ("enlaces", "Reconocer direcciones web y de correo"),
    ("completar", "Completar palabras"),
];
impl Opciones {
    pub fn campo(&mut self, clave: &str) -> Option<&mut bool> {
        Some(match clave {
            "mayuscula_frase" => &mut self.mayuscula_frase,
            "dos_mayusculas" => &mut self.dos_mayusculas,
            "reemplazar" => &mut self.reemplazar,
            "comillas_dobles" => &mut self.comillas_dobles,
            "comillas_simples" => &mut self.comillas_simples,
            "guiones" => &mut self.guiones,
            "negrita_subrayado" => &mut self.negrita_subrayado,
            "enlaces" => &mut self.enlaces,
            "completar" => &mut self.completar,
            _ => return None,
        })
    }
    pub fn valor(&self, clave: &str) -> bool {
        self.clone().campo(clave).is_some_and(|b| *b)
    }
    /// Reads `clave=si|no` lines; unknown keys and lines are ignored.
    pub fn leer(&mut self, texto: &str) {
        for l in texto.lines() {
            if let Some((k, v)) = l.trim().split_once('=') {
                if let Some(b) = self.campo(k.trim()) {
                    *b = v.trim() != "no";
                }
            }
        }
    }
    pub fn escribir(&self) -> String {
        CLAVES.iter().map(|(k, _)| format!("{k}={}\n", if self.valor(k) { "si" } else { "no" })).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Estilo {
    Negrita,
    Subrayado,
}
/// Replace bytes `desde..hasta` of the text given to `al_escribir` with `texto`.
#[derive(Clone, Debug, PartialEq)]
pub struct Cambio {
    pub desde: usize,
    pub hasta: usize,
    pub texto: String,
    pub estilo: Option<Estilo>,
    /// The new text becomes a hyperlink to this address.
    pub enlace: Option<String>,
}
/// Where the text is typed: a spreadsheet cell gets neither styles nor links, and is left
/// alone when it is a formula or looks like a number or a date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Donde {
    Texto,
    Celda,
}

/// Replacement table of one language: what is typed, and what it becomes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tabla {
    pares: BTreeMap<String, String>,
}
/// Common to every language (as in LibreOffice's lists).
const SIMBOLOS: [(&str, &str); 14] = [
    ("(c)", "©"),
    ("(C)", "©"),
    ("(r)", "®"),
    ("(R)", "®"),
    ("(tm)", "™"),
    ("(TM)", "™"),
    ("->", "→"),
    ("<-", "←"),
    ("=>", "⇒"),
    ("<=>", "⇔"),
    ("1/2", "½"),
    ("1/4", "¼"),
    ("3/4", "¾"),
    ("+-", "±"),
];
/// Typos and missing accents where the wrong form is never a word of its own.
const ESPANOL: [(&str, &str); 33] = [
    ("qeu", "que"),
    ("porqeu", "porque"),
    ("aunqeu", "aunque"),
    ("tambien", "también"),
    ("despues", "después"),
    ("ademas", "además"),
    ("atras", "atrás"),
    ("jamas", "jamás"),
    ("quizas", "quizás"),
    ("aqui", "aquí"),
    ("alli", "allí"),
    ("asi", "así"),
    ("facil", "fácil"),
    ("dificil", "difícil"),
    ("util", "útil"),
    ("ningun", "ningún"),
    ("algun", "algún"),
    ("tambíen", "también"),
    ("informacion", "información"),
    ("situacion", "situación"),
    ("educacion", "educación"),
    ("atencion", "atención"),
    ("razon", "razón"),
    ("corazon", "corazón"),
    ("camion", "camión"),
    ("cancion", "canción"),
    ("dias", "días"),
    ("telefono", "teléfono"),
    ("musica", "música"),
    ("pagína", "página"),
    ("hechar", "echar"),
    ("expontaneo", "espontáneo"),
    ("ezquema", "esquema"),
];
const INGLES: [(&str, &str); 30] = [
    ("teh", "the"),
    ("adn", "and"),
    ("i", "I"),
    ("im", "I'm"),
    ("ive", "I've"),
    ("dont", "don't"),
    ("doesnt", "doesn't"),
    ("didnt", "didn't"),
    ("isnt", "isn't"),
    ("cant", "can't"),
    ("couldnt", "couldn't"),
    ("wouldnt", "wouldn't"),
    ("shouldnt", "shouldn't"),
    ("youre", "you're"),
    ("thier", "their"),
    ("wich", "which"),
    ("becuase", "because"),
    ("untill", "until"),
    ("accross", "across"),
    ("recieve", "receive"),
    ("beleive", "believe"),
    ("seperate", "separate"),
    ("definately", "definitely"),
    ("occured", "occurred"),
    ("tommorow", "tomorrow"),
    ("tomorow", "tomorrow"),
    ("acheive", "achieve"),
    ("goverment", "government"),
    ("wierd", "weird"),
    ("alot", "a lot"),
];

/// `es-ES`, `es_ES` or `ES` → `es`.
pub fn lengua(idioma: &str) -> String {
    idioma.trim().split(['-', '_']).next().unwrap_or("").to_ascii_lowercase()
}

impl Tabla {
    /// The table that ships for a language (`es`, `en`…); others get the symbols only.
    pub fn por_defecto(idioma: &str) -> Tabla {
        let mut t = Tabla::default();
        let propias: &[(&str, &str)] = match lengua(idioma).as_str() {
            "es" => &ESPANOL,
            "en" => &INGLES,
            _ => &[],
        };
        for (a, b) in SIMBOLOS.iter().chain(propias) {
            if a != b && !a.contains(' ') {
                t.pares.insert(a.to_string(), b.to_string());
            }
        }
        t
    }
    /// One `typed<TAB>replacement` per line; bad lines are skipped.
    pub fn de_texto(s: &str) -> Tabla {
        let mut t = Tabla::default();
        for l in s.lines().take(20_000) {
            if let Some((a, b)) = l.split_once('\t') {
                let _ = t.poner(a, b);
            }
        }
        t
    }
    pub fn a_texto(&self) -> String {
        self.pares.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect()
    }
    pub fn buscar(&self, de: &str) -> Option<&str> {
        self.pares.get(de).map(String::as_str)
    }
    pub fn lista(&self) -> Vec<(&str, &str)> {
        self.pares.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
    }
    pub fn len(&self) -> usize {
        self.pares.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pares.is_empty()
    }
    /// Adds or changes an entry. What is typed is one word (it is matched when it ends).
    pub fn poner(&mut self, de: &str, a: &str) -> Result<(), String> {
        let (de, a) = (de.trim(), a.trim());
        if de.is_empty() || de.contains(char::is_whitespace) {
            return Err("lo que se escribe debe ser una sola palabra, sin espacios".into());
        }
        if a.is_empty() || a.contains(['\t', '\n', '\r']) || de.chars().count() > 80 || a.chars().count() > 200 {
            return Err("ese reemplazo no vale".into());
        }
        self.pares.insert(de.to_string(), a.to_string());
        Ok(())
    }
    pub fn quitar(&mut self, de: &str) -> bool {
        self.pares.remove(de).is_some()
    }
}

/// Opening and closing typographic quotes of a language: double, then single.
pub fn comillas(idioma: &str) -> [char; 4] {
    match lengua(idioma).as_str() {
        "de" => ['„', '“', '‚', '‘'],
        "fr" => ['«', '»', '‹', '›'],
        // es-ES in LibreOffice uses the English ones too.
        _ => ['“', '”', '‘', '’'],
    }
}

/// The word before the full stop is an abbreviation or an initial: no new sentence.
pub fn abreviatura(antes: &str) -> bool {
    const LISTA: [&str; 40] = [
        "etc", "sr", "sra", "srta", "sres", "dr", "dra", "ud", "uds", "vd", "vds", "d", "dña", "pág", "págs", "núm", "art", "cap", "ej", "aprox", "tel", "av", "avda", "fig", "vol", "ed", "vs", "cf", "pp", "c", "mr", "mrs", "ms", "st", "no", "approx", "dept", "inc", "ltd", "jr",
    ];
    let t = antes.trim_end_matches('.');
    let w: String = t.chars().rev().take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
    w.chars().count() == 1 || LISTA.contains(&w.to_lowercase().as_str())
}

/// Ends a word: the corrections of that word happen when one of these is typed.
pub fn separador(c: char) -> bool {
    c.is_whitespace() || ",.;:!?)]}»”’".contains(c)
}
const ABREN: &str = "¿¡([{\"'«“‘„‚‹";
const CIERRAN: &str = ")]}\"'»”’›.,;:!?…";

/// Address that becomes a link: its destination.
fn direccion(s: &str) -> Option<String> {
    let l = s.to_ascii_lowercase();
    let cuerpo = |p: &str| s.len() > p.len() + 2 && s[p.len()..].contains('.') || p == "mailto:" && s.len() > 9;
    for p in ["http://", "https://", "ftp://", "mailto:"] {
        if l.starts_with(p) && cuerpo(p) {
            return Some(s.to_string());
        }
    }
    if l.starts_with("www.") && s.len() > 6 && s[4..].contains('.') {
        return Some(format!("https://{s}"));
    }
    let (u, d) = s.split_once('@')?;
    let bien = !u.is_empty() && !d.starts_with('.') && !d.ends_with('.') && d.contains('.') && !d.contains('@') && s.chars().all(|c| c.is_alphanumeric() || "._%+-@".contains(c));
    bien.then(|| format!("mailto:{s}"))
}
fn parece_direccion(s: &str) -> bool {
    s.contains("://") || s.contains('@') || s.contains('\\') || s.to_ascii_lowercase().starts_with("www.") || s.matches('/').count() >= 2
}

/// Like `Tabla::buscar`, also for a capitalised word: `Teh` → `The`.
fn reemplazo(t: &Tabla, w: &str) -> Option<String> {
    if let Some(r) = t.buscar(w) {
        return Some(r.to_string());
    }
    let mut c = w.chars();
    let p = c.next()?;
    if p.is_uppercase() && c.clone().all(|x| !x.is_uppercase()) {
        let r = t.buscar(&w.to_lowercase())?;
        return Some(mayuscula(r));
    }
    None
}
fn mayuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect())
}

/// A word is about to end, or a quote was typed: what to change. `s` is the text from the
/// start of the paragraph (or of the cell) up to the cursor, with what was just typed at
/// the end; `inicio` says if `s` really starts a paragraph. Ranges are bytes of `s`.
pub fn al_escribir(s: &str, op: &Opciones, tabla: &Tabla, idioma: &str, donde: Donde, inicio: bool) -> Option<Cambio> {
    let ult = s.chars().next_back()?;
    if donde == Donde::Celda {
        // Formulas, numbers, dates and the like are typed as they are.
        let c = s.trim_start().chars().next()?;
        if c.is_ascii_digit() || "=+-@".contains(c) {
            return None;
        }
    }
    let cambio = |desde, hasta, texto: String| Some(Cambio { desde, hasta, texto, estilo: None, enlace: None });
    let antes = s[..s.len() - ult.len_utf8()].chars().next_back();
    // Quotes change as they are typed.
    if (ult == '"' && op.comillas_dobles) || (ult == '\'' && op.comillas_simples) {
        let [ad, cd, asim, cs] = comillas(idioma);
        let abre = antes.is_none_or(|c| c.is_whitespace() || "([{¿¡-–—/\u{a0}".contains(c) || [ad, asim, '«', '“', '‘'].contains(&c));
        let q = match (ult, abre) {
            ('"', true) => ad,
            ('"', false) => cd,
            // Apostrophe and closing single quote are the same character.
            (_, true) => asim,
            (_, false) => {
                if antes.is_some_and(char::is_alphanumeric) {
                    '’'
                } else {
                    cs
                }
            }
        };
        return cambio(s.len() - 1, s.len(), q.to_string());
    }
    if !separador(ult) {
        return None;
    }
    let cuerpo = &s[..s.len() - ult.len_utf8()];
    if cuerpo.is_empty() {
        return None;
    }
    let texto = donde == Donde::Texto;
    // *bold* and _underline_, possibly over several words.
    if texto && op.negrita_subrayado {
        for (m, estilo) in [('*', Estilo::Negrita), ('_', Estilo::Subrayado)] {
            if let Some(c) = marcado(cuerpo, m) {
                return Some(Cambio { estilo: Some(estilo), ..c });
            }
        }
    }
    let t0 = cuerpo.char_indices().rev().find(|c| c.1.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8());
    let ficha = &cuerpo[t0..];
    if ficha.is_empty() {
        return None;
    }
    let lead_de = |f: &str| f.chars().take_while(|c| ABREN.contains(*c)).map(char::len_utf8).sum::<usize>();
    let nucleo_de = |f: &str| f[lead_de(f)..].trim_end_matches(|c| CIERRAN.contains(c)).to_string();
    let lead = lead_de(ficha);
    let nucleo = nucleo_de(ficha);
    if texto && op.enlaces {
        if let Some(d) = direccion(&nucleo) {
            let a = t0 + lead;
            return Some(Cambio { desde: a, hasta: a + nucleo.len(), texto: nucleo, estilo: None, enlace: Some(d) });
        }
    }
    if parece_direccion(ficha) {
        return None;
    }
    let mut nueva = ficha.to_string();
    if op.reemplazar {
        if nueva.ends_with("...") {
            nueva.truncate(nueva.len() - 3);
            nueva.push('…');
        }
        if let Some(r) = reemplazo(tabla, &nueva) {
            nueva = r;
        } else {
            let (l, n) = (lead_de(&nueva), nucleo_de(&nueva));
            if let Some(r) = reemplazo(tabla, &n).filter(|_| !n.is_empty()) {
                nueva = format!("{}{r}{}", &nueva[..l], &nueva[l + n.len()..]);
            }
        }
    }
    // Capitals only on words of letters, and not yet after a full stop or a colon: they
    // may be part of an address, and the next space corrects the word anyway.
    let (l, n) = (lead_de(&nueva), nucleo_de(&nueva));
    let letras = !matches!(ult, '.' | ':') && !n.is_empty() && n.chars().all(|c| c.is_alphabetic() || "-'’".contains(c)) && n.chars().next().is_some_and(char::is_alphabetic);
    if letras {
        let v: Vec<char> = n.chars().collect();
        let mut w = v.clone();
        let resto_min = v.len() >= 3 && v[2..].iter().all(|c| !c.is_alphabetic() || c.is_lowercase());
        // «PCs» and «CDs» are plurals of acronyms.
        if op.dos_mayusculas && v[0].is_uppercase() && v[1].is_uppercase() && resto_min && !(v.len() == 3 && v[2] == 's') {
            w[1] = v[1].to_lowercase().next().unwrap_or(v[1]);
        }
        let todo_min = v.iter().all(|c| !c.is_alphabetic() || c.is_lowercase());
        if op.mayuscula_frase && todo_min {
            let previo = cuerpo[..t0].trim_end_matches(|c: char| c.is_whitespace() || "¿¡\"«“'‘(-—–".contains(c));
            let empieza = previo.is_empty() && inicio;
            let tras_punto = previo.ends_with(['.', '!', '?', '…']) && !abreviatura(previo);
            if empieza || tras_punto {
                let m: Vec<char> = v[0].to_uppercase().collect();
                w.splice(0..1, m);
            }
        }
        if w != v {
            let w: String = w.into_iter().collect();
            nueva = format!("{}{w}{}", &nueva[..l], &nueva[l + n.len()..]);
        }
    }
    // Dashes: «a - b» and «a -- b» get an en dash, «a--b» an em dash.
    let mut ini = t0;
    let mut previo = String::new();
    if op.guiones {
        let (l, n) = (lead_de(&nueva), nucleo_de(&nueva));
        if n.contains("--") {
            let mut r = String::new();
            let cs: Vec<char> = n.chars().collect();
            let mut i = 0;
            while i < cs.len() {
                if cs[i] == '-' && i + 1 < cs.len() && cs[i + 1] == '-' && i > 0 && cs[i - 1].is_alphanumeric() && cs.get(i + 2).is_some_and(|c| c.is_alphanumeric()) {
                    r.push('—');
                    i += 2;
                } else {
                    r.push(cs[i]);
                    i += 1;
                }
            }
            nueva = format!("{}{r}{}", &nueva[..l], &nueva[l + n.len()..]);
        }
        let pre = &cuerpo[..t0];
        let empieza_bien = nucleo_de(&nueva).chars().next().is_some_and(char::is_alphanumeric);
        for guion in [" -- ", " - "] {
            if let Some(p) = pre.strip_suffix(guion) {
                if empieza_bien && p.chars().next_back().is_some_and(|c| !c.is_whitespace() && c != '-') {
                    ini = p.len();
                    previo = " – ".to_string();
                    break;
                }
            }
        }
    }
    let viejo = &cuerpo[ini..];
    let nuevo = format!("{previo}{nueva}");
    if viejo == nuevo {
        return None;
    }
    // Only the part that changes: the rest keeps its formatting.
    let pre = viejo.chars().zip(nuevo.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let (vr, nr) = (&viejo[pre..], &nuevo[pre..]);
    let suf = vr.chars().rev().zip(nr.chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    cambio(ini + pre, ini + viejo.len() - suf, nuevo[pre..nuevo.len() - suf].to_string())
}

/// `*text*` (or `_text_`) that ends `s`: the change that leaves only `text`.
fn marcado(s: &str, m: char) -> Option<Cambio> {
    let fin = s.strip_suffix(m)?;
    let j = fin.rfind(m)?;
    let dentro = &fin[j + 1..];
    let ok_antes = s[..j].chars().next_back().is_none_or(|c| c.is_whitespace() || ABREN.contains(c));
    let bien = ok_antes && !dentro.is_empty() && !dentro.starts_with(char::is_whitespace) && !dentro.ends_with(char::is_whitespace) && dentro.chars().any(char::is_alphanumeric);
    bien.then(|| Cambio { desde: j, hasta: s.len(), texto: dentro.to_string(), estilo: None, enlace: None })
}

/// Words worth completing: long enough, letters only.
pub fn recoger(texto: &str, min: usize, palabras: &mut BTreeSet<String>) {
    for w in texto.split(|c: char| !c.is_alphabetic() && c != '-' && c != '\'') {
        let w = w.trim_matches(['-', '\'']);
        if w.chars().count() >= min && w.len() <= 60 && palabras.len() < 20_000 {
            palabras.insert(w.to_string());
        }
    }
}
/// The rest of the first known word that starts with the word being typed (3 letters or more).
pub fn completar<'a>(prefijo: &str, palabras: &'a BTreeSet<String>) -> Option<&'a str> {
    if prefijo.chars().count() < 3 || !prefijo.chars().all(char::is_alphabetic) {
        return None;
    }
    let w = palabras.range(prefijo.to_string()..).next().filter(|w| w.starts_with(prefijo) && w.len() > prefijo.len())?;
    Some(&w[prefijo.len()..])
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Types `s` char by char through the rules, as an editor would.
    fn teclear(s: &str, op: &Opciones, idioma: &str, donde: Donde) -> (String, Vec<Cambio>) {
        let t = Tabla::por_defecto(idioma);
        let mut texto = String::new();
        let mut v = vec![];
        for c in s.chars() {
            texto.push(c);
            if let Some(x) = al_escribir(&texto, op, &t, idioma, donde, true) {
                texto.replace_range(x.desde..x.hasta, &x.texto);
                v.push(x);
            }
        }
        (texto, v)
    }
    fn es(s: &str) -> String {
        teclear(s, &Opciones::default(), "es-ES", Donde::Texto).0
    }
    fn solo(clave: &str) -> Opciones {
        let mut o = Opciones::default();
        for (k, _) in CLAVES {
            *o.campo(k).unwrap() = k == clave;
        }
        o
    }

    #[test]
    fn mayuscula_de_frase() {
        let o = solo("mayuscula_frase");
        let f = |s| teclear(s, &o, "es", Donde::Texto).0;
        assert_eq!(f("hola mundo. que tal? bien! y tú… vale "), "Hola mundo. Que tal? Bien! Y tú… Vale ");
        // Abbreviations, initials and what is not a word keep their case.
        assert_eq!(f("vino el sr. pérez, la j. garcía etc. y más. www.ejemplo.com. 3 pisos. iPhone "), "Vino el sr. pérez, la j. garcía etc. y más. www.ejemplo.com. 3 pisos. iPhone ");
        assert_eq!(f("¿qué tal? «bien» "), "¿Qué tal? «Bien» ");
        // Not at the start of a paragraph if the text does not start one.
        let t = Tabla::default();
        assert_eq!(al_escribir("hola ", &o, &t, "es", Donde::Texto, false), None);
        assert_eq!(al_escribir("hola ", &o, &t, "es", Donde::Texto, true).map(|c| c.texto), Some("H".into()));
    }

    #[test]
    fn dos_mayusculas() {
        let o = solo("dos_mayusculas");
        let f = |s| teclear(s, &o, "es", Donde::Texto).0;
        assert_eq!(f("HOla THe PCs CDs ONU OTan MAdrid, "), "Hola The PCs CDs ONU Otan Madrid, ");
    }

    #[test]
    fn tabla_de_reemplazo() {
        let o = solo("reemplazar");
        let f = |s, i| teclear(s, &o, i, Donde::Texto).0;
        assert_eq!(f("(c) 2026 -> qeu tambien... (r) 1/2 ", "es"), "© 2026 → que también… ® ½ ");
        assert_eq!(f("teh cat adn i dont know. Teh end ", "en"), "the cat and I don't know. The end ");
        // Inside punctuation, and only whole words.
        assert_eq!(f("(tambien) «qeu» tambienes 11/2 ", "es"), "(también) «que» tambienes 11/2 ");
        // Other languages only get the symbols.
        assert_eq!(f("teh (c) ", "fr"), "teh © ");
        let mut t = Tabla::por_defecto("es");
        assert!(t.poner("dr", "doctor").is_ok());
        assert!(t.poner("dos palabras", "x").is_err());
        assert!(t.poner("x", "").is_err());
        assert!(t.quitar("qeu"));
        let t2 = Tabla::de_texto(&t.a_texto());
        assert_eq!(t, t2);
        assert_eq!(t2.buscar("dr"), Some("doctor"));
        assert_eq!(t2.buscar("qeu"), None);
    }

    #[test]
    fn comillas_por_idioma() {
        let o = solo("comillas_dobles");
        assert_eq!(teclear("dijo \"hola\" y (\"no\") ", &o, "es-ES", Donde::Texto).0, "dijo “hola” y (“no”) ");
        assert_eq!(teclear("\"ja\" ", &o, "de-DE", Donde::Texto).0, "„ja“ ");
        assert_eq!(teclear("\"oui\" ", &o, "fr", Donde::Texto).0, "«oui» ");
        let o = solo("comillas_simples");
        assert_eq!(teclear("it's 'so' l'home ", &o, "en", Donde::Texto).0, "it’s ‘so’ l’home ");
        // Off: straight quotes stay.
        let o = solo("guiones");
        assert_eq!(teclear("\"a\" 'b' ", &o, "es", Donde::Texto).0, "\"a\" 'b' ");
    }

    #[test]
    fn guiones() {
        let o = solo("guiones");
        let f = |s| teclear(s, &o, "es", Donde::Texto).0;
        assert_eq!(f("uno - dos y tres -- cuatro, a--b, x-y -5 - "), "uno – dos y tres – cuatro, a—b, x-y -5 - ");
    }

    #[test]
    fn negrita_subrayado_y_enlaces() {
        let o = Opciones::default();
        let t = Tabla::default();
        let c = al_escribir("es *muy bueno* ", &o, &t, "es", Donde::Texto, false).unwrap();
        assert_eq!((c.desde, c.hasta, c.texto.as_str(), c.estilo), (3, 14, "muy bueno", Some(Estilo::Negrita)));
        let c = al_escribir("un _dato_.", &o, &t, "es", Donde::Texto, false).unwrap();
        assert_eq!((c.texto.as_str(), c.estilo), ("dato", Some(Estilo::Subrayado)));
        // Identifiers and lone marks are left alone.
        assert_eq!(al_escribir("mi_var_ ", &o, &t, "es", Donde::Texto, false), None);
        assert_eq!(al_escribir("2 * 3 * ", &o, &t, "es", Donde::Texto, false), None);
        assert_eq!(al_escribir("** ", &o, &t, "es", Donde::Texto, false), None);
        let c = al_escribir("ve a www.ejemplo.com, ", &o, &t, "es", Donde::Texto, false).unwrap();
        assert_eq!((c.desde, c.texto.as_str(), c.enlace.as_deref()), (5, "www.ejemplo.com", Some("https://www.ejemplo.com")));
        let c = al_escribir("(https://a.es/x?y=1) ", &o, &t, "es", Donde::Texto, false).unwrap();
        assert_eq!(c.enlace.as_deref(), Some("https://a.es/x?y=1"));
        let c = al_escribir("pepe@correo.es ", &o, &t, "es", Donde::Texto, false).unwrap();
        assert_eq!(c.enlace.as_deref(), Some("mailto:pepe@correo.es"));
        // In a cell, neither styles nor links.
        assert_eq!(al_escribir("*a* www.x.com ", &o, &t, "es", Donde::Celda, false), None);
        assert_eq!(al_escribir("x@y ", &o, &t, "es", Donde::Texto, false), None);
    }

    #[test]
    fn celdas_sin_formulas_ni_numeros() {
        let o = Opciones::default();
        let f = |s| teclear(s, &o, "es", Donde::Celda).0;
        assert_eq!(f("=si(a1=\"x\"; \"hola. que\") "), "=si(a1=\"x\"; \"hola. que\") ");
        assert_eq!(f("1/2 "), "1/2 ");
        assert_eq!(f("-3 (c) "), "-3 (c) ");
        assert_eq!(f("hola qeu (c) \"x\" "), "Hola que © “x” ");
    }

    #[test]
    fn todo_junto_y_minimo() {
        assert_eq!(es("tambien. teh HOla ... fin "), "También. Teh Hola … Fin ");
        // The change is only what differs: the separator and the rest stay.
        let o = Opciones::default();
        let c = al_escribir("la camion ", &o, &Tabla::por_defecto("es"), "es", Donde::Texto, false).unwrap();
        assert_eq!((c.desde, c.hasta, c.texto.as_str()), (7, 8, "ó"));
        assert_eq!(al_escribir("", &o, &Tabla::default(), "es", Donde::Texto, true), None);
        assert_eq!(al_escribir(" ", &o, &Tabla::default(), "es", Donde::Texto, true), None);
        assert_eq!(al_escribir("hola", &o, &Tabla::default(), "es", Donde::Texto, true), None);
    }

    #[test]
    fn opciones_se_leen_y_escriben() {
        let mut o = Opciones::default();
        o.leer("guiones=no\ncompletar=si\nbasura\nzz=no\n");
        assert!(!o.guiones && o.completar && o.reemplazar);
        let mut p = Opciones::default();
        p.leer(&o.escribir());
        assert_eq!(o, p);
    }

    #[test]
    fn completar_palabras() {
        let mut v = BTreeSet::new();
        recoger("La ortografía, ortográfico y extraordinario-mente; no", 8, &mut v);
        assert!(v.contains("ortografía") && v.contains("extraordinario-mente") && !v.contains("no"));
        assert_eq!(completar("ortogra", &v), Some("fía"));
        assert_eq!(completar("or", &v), None);
        assert_eq!(completar("ortografía", &v), None);
        assert_eq!(completar("zzz", &v), None);
    }
}
