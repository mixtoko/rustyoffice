use super::*;

fn trozos(s: &str) -> Vec<&str> {
    palabras(s).into_iter().map(|(a, b)| &s[a..b]).collect()
}

/// A temporary folder of its own for each test.
fn carpeta(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oficina-orto-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn corta_palabras_como_libreoffice() {
    assert_eq!(trozos("Hola, mundo: ¿qué tal?"), ["Hola", "mundo", "qué", "tal"]);
    // Acronyms, digits and single letters are not checked.
    assert_eq!(trozos("La ONU y la OTAN en 2024: A4, mp3, 3er, x"), ["La", "la", "en"]);
    // Addresses and e-mails are left out whole.
    assert_eq!(trozos("ve a https://ejemplo.com/xyzzy o www.qwe.es, o a pepe@qwe.com ya"), ["ve", "ya"]);
    // Apostrophes and hyphens inside the word; quotes and stray hyphens outside.
    assert_eq!(trozos("l'home d’aquí 'hola' físico-químico - fin-"), ["l'home", "d’aquí", "hola", "físico-químico", "fin"]);
    // Ranges are in bytes and respect accented letters.
    let s = "ñandú\u{a0}camión";
    assert_eq!(palabras(s), [(0, 7), (9, 16)]);
    assert_eq!(trozos("ca\u{ad}mión"), ["ca\u{ad}mión"]);
    assert!(palabras("").is_empty());
    assert!(palabras("   ---  ...").is_empty());
}

#[test]
fn nombres_de_idioma() {
    assert_eq!(normalizar("es-ES"), "es_ES");
    assert_eq!(normalizar("ca_es"), "ca_ES");
    assert_eq!(normalizar("EN"), "en");
    assert!(buscar("../../etc/passwd").is_none());
    assert!(buscar("").is_none());
}

const AFF: &str = "SET ISO8859-1\nTRY esianrtolcdugmphbyfvkwz\nREP 1\nREP k c\nSFX S Y 1\nSFX S ón ones ón\nKEEPCASE K\nFORBIDDENWORD F\n";

#[test]
fn diccionarios_del_sistema_y_latin1() {
    let d = carpeta("sistema");
    // An "xx_XX" dictionary in Latin-1, like the old myspell ones.
    let dic: Vec<u8> = "4\ncanción/S\ncasa\nNASA/K\nmalo/F\n".chars().map(|c| c as u32 as u8).collect();
    std::fs::write(d.join("xx_XX.aff"), AFF.chars().map(|c| c as u32 as u8).collect::<Vec<u8>>()).unwrap();
    std::fs::write(d.join("xx_XX.dic"), dic).unwrap();
    std::fs::write(d.join("hyph_xx_XX.dic"), "x").unwrap();
    std::env::set_var("OFICINA_DICCIONARIOS", &d);
    assert_eq!(disponibles(), ["xx_XX"]);
    // Another variant of the same language works; another language does not.
    assert!(buscar("xx-YY").is_some());
    assert!(buscar("zz").is_none());
    let x = Diccionario::cargar("xx-XX").unwrap();
    assert_eq!(x.nombre, "xx_XX");
    assert!(x.correcta("canción") && x.correcta("canciones") && x.correcta("Canción") && x.correcta("CASA"));
    assert!(!x.correcta("cancion") && !x.correcta("malo") && !x.correcta("Nasa"));
    assert!(x.correcta("ca\u{ad}sa"));
    assert_eq!(x.sugerencias("kasa", 5).first().map(String::as_str), Some("casa"));
    assert!(x.sugerencias("cancion", 5).contains(&"canción".to_string()));
    let mut c = Corrector::nuevo(std::sync::Arc::new(x));
    assert!(c.correcta("casa") && c.correcta("casa") && !c.correcta("cosa"));
    std::env::remove_var("OFICINA_DICCIONARIOS");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn diccionario_roto_no_tumba_nada() {
    for (a, d) in [("FLAG num\nSFX", "x\n\u{0}/999999999999\n"), ("", ""), ("PFX A Y 9\n", "2\nb/A\n")] {
        let _ = std::panic::catch_unwind(|| Diccionario::de_textos(a, d).map(|x| x.correcta("b")));
    }
    let d = carpeta("roto");
    std::fs::write(d.join("a.aff"), "SET KOI8-R\n").unwrap();
    std::fs::write(d.join("a.dic"), "1\nx\n").unwrap();
    assert!(Diccionario::de_archivos(&d.join("a.aff"), &d.join("a.dic")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn espanol_del_sistema() {
    let (a, d) = (Path::new("/usr/share/hunspell/es_ES.aff"), Path::new("/usr/share/hunspell/es_ES.dic"));
    if !a.exists() || !d.exists() {
        return;
    }
    let t = std::time::Instant::now();
    let x = Diccionario::de_archivos(a, d).unwrap();
    eprintln!("es_ES cargado en {:?}", t.elapsed());
    for w in ["camión", "Madrid", "rápidamente", "físico-químico", "dámelo", "ESPAÑA", "etc"] {
        assert!(x.correcta(w), "{w}");
    }
    for w in ["camion", "madrid", "ortografico", "holaa"] {
        assert!(!x.correcta(w), "{w}");
    }
    let t = std::time::Instant::now();
    let s = x.sugerencias("camion", 5);
    eprintln!("sugerencias en {:?}", t.elapsed());
    assert_eq!(s.first().map(String::as_str), Some("camión"));
    assert!(x.sugerencias("ortografico", 5).contains(&"ortográfico".to_string()));
}

#[test]
fn diccionario_personal() {
    let d = carpeta("personal");
    let r = d.join("rustyoffice/diccionario.txt");
    let mut p = Personal::cargar(Some(r.clone()));
    assert!(p.is_empty() && !p.contiene("Folio"));
    p.anadir("Folio").unwrap();
    p.anadir("xyzzy").unwrap();
    assert!(p.anadir("").is_err() && p.anadir("a\nb").is_err());
    assert_eq!(std::fs::read_to_string(&r).unwrap(), "Folio\nxyzzy\n");
    // What someone else added in the meantime is kept.
    std::fs::write(&r, "Folio\nxyzzy\notra\n").unwrap();
    p.anadir("Ábaco").unwrap();
    let q = Personal::cargar(Some(r.clone()));
    assert!(q.contiene("Folio") && q.contiene("otra") && q.contiene("Ábaco") && q.len() == 4);
    // No leftover temporary files.
    assert_eq!(std::fs::read_dir(r.parent().unwrap()).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&d);
}
